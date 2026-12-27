use eframe::glow::{self, Context, HasContext};

use super::Sample;

const COMMON: &str = include_str!("common.glsl");
const SCREEN: &str = include_str!("screen.vert");
const SHADERS: [(&str, &str); 3] = [
    (SCREEN, include_str!("ember.frag")),
    (SCREEN, include_str!("orrery.frag")),
    (include_str!("array.vert"), include_str!("array.frag")),
];

struct Scene {
    program: glow::Program,
    time: glow::UniformLocation,
}

#[derive(Default)]
pub(super) struct Renderer {
    resolution: [u32; 2],
    extreme: bool,
    target: Option<glow::Framebuffer>,
    color: Option<glow::Renderbuffer>,
    depth: Option<glow::Renderbuffer>,
    vao: Option<glow::VertexArray>,
    scenes: Vec<Scene>,
}

fn check(gl: &Context) -> Result<(), String> {
    let code = unsafe { gl.get_error() };
    if code == glow::NO_ERROR {
        Ok(())
    } else {
        Err(format!("GPU rendering failed (OpenGL error 0x{code:04x})."))
    }
}

fn program(gl: &Context, vertex: &str, fragment: &str, extreme: bool) -> Result<Scene, String> {
    let version = if gl.version().is_embedded {
        "#version 300 es\nprecision highp float;\nprecision highp int;"
    } else {
        "#version 330 core"
    };
    let variant = if extreme { "#define EXTREME 1\n" } else { "" };
    unsafe {
        let program = gl.create_program()?;
        let link = || {
            for (stage, source) in [
                (glow::VERTEX_SHADER, vertex),
                (glow::FRAGMENT_SHADER, fragment),
            ] {
                let shader = gl.create_shader(stage)?;
                gl.shader_source(shader, &format!("{version}\n{variant}{COMMON}\n{source}"));
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    let log = gl.get_shader_info_log(shader);
                    gl.delete_shader(shader);
                    return Err(format!("GPU shader compilation failed. {log}"));
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(format!(
                    "GPU shader link failed. {}",
                    gl.get_program_info_log(program)
                ));
            }
            let time = gl
                .get_uniform_location(program, "t")
                .ok_or("Missing scene clock.")?;
            Ok(Scene { program, time })
        };
        let result = link();
        if result.is_err() {
            gl.delete_program(program);
        }
        result
    }
}

impl Renderer {
    fn init(&mut self, gl: &Context) -> Result<(), String> {
        unsafe {
            let name = gl.get_parameter_string(glow::RENDERER).to_lowercase();
            if name.is_empty()
                || [
                    "llvmpipe",
                    "softpipe",
                    "swrast",
                    "swiftshader",
                    "software",
                    "gdi generic",
                    "microsoft basic render",
                ]
                .iter()
                .any(|label| name.contains(label))
            {
                return Err(
                    "GPU tests require hardware acceleration. A software renderer is active."
                        .into(),
                );
            }
            let [width, height] = self.resolution.map(|size| size as i32);
            let max_size = gl.get_parameter_i32(glow::MAX_RENDERBUFFER_SIZE);
            let mut viewport_limit = [0; 2];
            gl.get_parameter_i32_slice(glow::MAX_VIEWPORT_DIMS, &mut viewport_limit);
            if width > max_size.min(viewport_limit[0]) || height > max_size.min(viewport_limit[1]) {
                return Err(format!(
                    "This adapter does not support a {width} x {height} target."
                ));
            }
            self.vao = Some(gl.create_vertex_array()?);
            self.target = Some(gl.create_framebuffer()?);
            gl.bind_framebuffer(glow::FRAMEBUFFER, self.target);
            for (storage, format, point) in [
                (&mut self.color, glow::RGBA8, glow::COLOR_ATTACHMENT0),
                (
                    &mut self.depth,
                    glow::DEPTH_COMPONENT24,
                    glow::DEPTH_ATTACHMENT,
                ),
            ] {
                *storage = Some(gl.create_renderbuffer()?);
                gl.bind_renderbuffer(glow::RENDERBUFFER, *storage);
                gl.renderbuffer_storage(glow::RENDERBUFFER, format, width, height);
                gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, point, glow::RENDERBUFFER, *storage);
            }
            if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                return Err(format!(
                    "Could not allocate the {width} x {height} GPU target."
                ));
            }
            for (vertex, fragment) in SHADERS {
                self.scenes
                    .push(program(gl, vertex, fragment, self.extreme)?);
            }
            check(gl)
        }
    }

    pub(super) fn destroy(self, gl: &Context) {
        unsafe {
            for scene in self.scenes {
                gl.delete_program(scene.program);
            }
            if let Some(target) = self.target {
                gl.delete_framebuffer(target);
            }
            for buffer in [self.color, self.depth].into_iter().flatten() {
                gl.delete_renderbuffer(buffer);
            }
            if let Some(vao) = self.vao {
                gl.delete_vertex_array(vao);
            }
        }
    }

    pub(super) fn draw(&self, gl: &Context, scene: usize, time: f32) {
        unsafe {
            gl.uniform_1_f32(Some(&self.scenes[scene].time), time);
            if scene == 2 {
                gl.clear_buffer_f32_slice(glow::COLOR, 0, &[0.008, 0.06, 0.068, 1.0]);
                gl.clear_buffer_f32_slice(glow::DEPTH, 0, &[1.0]);
                // Six sectors per crystal. Extreme adds two more beveled bands.
                let (vertices, pillars) = if self.extreme {
                    (162, 640 * 480)
                } else {
                    (90, 320 * 240)
                };
                gl.draw_arrays_instanced(glow::TRIANGLES, 0, vertices, pillars);
            } else {
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
        }
    }
}

// Save the callback's actual bindings, including separate read and draw
// targets. Restore them on allocation, compilation and render failures too.
pub(super) fn paint(
    gl: &Context,
    renderer: &mut Option<Renderer>,
    sample: &mut Sample,
    visible: bool,
) -> Result<(), String> {
    let version = gl.version();
    let minimum = if version.is_embedded { (3, 0) } else { (3, 3) };
    if (version.major, version.minor) < minimum {
        return Err("The GPU tests need OpenGL 3.3 or OpenGL ES 3.0.".into());
    }
    unsafe {
        let mut viewport = [0; 4];
        gl.get_parameter_i32_slice(glow::VIEWPORT, &mut viewport);
        let [x, y, w, h] = viewport;
        let read = gl.get_parameter_framebuffer(glow::READ_FRAMEBUFFER_BINDING);
        let draw = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
        let buffer = gl.get_parameter_renderbuffer(glow::RENDERBUFFER_BINDING);
        let vao = gl.get_parameter_vertex_array(glow::VERTEX_ARRAY_BINDING);
        let program = gl.get_parameter_program(glow::CURRENT_PROGRAM);
        let depth_write = gl.get_parameter_bool(glow::DEPTH_WRITEMASK);
        let caps = [glow::BLEND, glow::DEPTH_TEST, glow::SCISSOR_TEST];
        let saved = caps.map(|cap| gl.is_enabled(cap));
        let result = (|| {
            // A preset change replaces the entire target before timing starts.
            // Release old storage first so memory use stays bounded on small GPUs.
            // Both 4K presets use the same target size but different programs.
            if renderer
                .as_ref()
                .is_some_and(|r| r.resolution != sample.resolution || r.extreme != sample.extreme)
                && let Some(old) = renderer.take()
            {
                old.destroy(gl);
            }
            if renderer.is_none() {
                let mut new = Renderer {
                    resolution: sample.resolution,
                    extreme: sample.extreme,
                    ..Renderer::default()
                };
                if let Err(error) = new.init(gl) {
                    new.destroy(gl);
                    return Err(error);
                }
                *renderer = Some(new);
            }
            let renderer = renderer.as_ref().unwrap();
            let [width, height] = renderer.resolution.map(|size| size as i32);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            if sample.scene == 2 {
                gl.enable(glow::DEPTH_TEST);
                gl.depth_mask(true);
            } else {
                gl.disable(glow::DEPTH_TEST);
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, renderer.target);
            gl.viewport(0, 0, width, height);
            gl.bind_vertex_array(renderer.vao);
            gl.use_program(Some(renderer.scenes[sample.scene].program));
            sample.render(gl, renderer);
            if visible {
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, draw);
                gl.enable(glow::SCISSOR_TEST);
                gl.blit_framebuffer(
                    0,
                    0,
                    width,
                    height,
                    x,
                    y,
                    x + w,
                    y + h,
                    glow::COLOR_BUFFER_BIT,
                    glow::LINEAR,
                );
            }
            check(gl)
        })();
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, read);
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, draw);
        gl.bind_renderbuffer(glow::RENDERBUFFER, buffer);
        gl.bind_vertex_array(vao);
        gl.use_program(program);
        gl.viewport(x, y, w, h);
        gl.depth_mask(depth_write);
        for (cap, enabled) in caps.into_iter().zip(saved) {
            if enabled {
                gl.enable(cap);
            } else {
                gl.disable(cap);
            }
        }
        result
    }
}
