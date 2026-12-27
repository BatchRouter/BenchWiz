enable wgpu_mesh_shader;

// 512 x 288 meshlets, each 7 x 7 cells. Adjacent patches reconstruct the
// same world coordinate on shared edges. A final row covers the sky.
struct Vertex {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
}
struct Triangle {
    @builtin(triangle_indices) corners: vec3u,
}
struct Patch {
    @builtin(vertex_count) vertex_count: u32,
    @builtin(primitive_count) primitive_count: u32,
    @builtin(vertices) vertices: array<Vertex, 64>,
    @builtin(primitives) primitives: array<Triangle, 98>,
}
var<workgroup> tileOut: Patch;
@group(0) @binding(0) var<uniform> clock: vec4f;

fn hash(p: vec2f) -> f32 {
    var v = fract(p.xyx * vec3f(0.1031, 0.1030, 0.0973));
    v += dot(v, v.yzx + 33.33);
    return fract((v.x + v.y) * v.z);
}

fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let s = smoothstep(vec2f(0.), vec2f(1.), fract(p));
    return mix(mix(hash(i), hash(i + vec2f(1,0)), s.x),
               mix(hash(i + vec2f(0,1)), hash(i + vec2f(1,1)), s.x), s.y);
}

fn ridge(p: vec2f) -> f32 {
    var q = p;
    var height = 0.;
    var gain = 0.55;
    for (var i = 0; i < 6; i++) {
        height += gain * (1. - abs(2. * noise(q) - 1.));
        q = mat2x2f(1.63, 1.22, -1.22, 1.63) * q + 8.11;
        gain *= 0.51;
    }
    return height;
}

fn channel(z: f32) -> f32 {
    return 3.2 * sin(0.077 * z) + 1.55 * cos(0.24 * z);
}

fn land(uv: vec2f, t: f32) -> Vertex {
    let z = 1.15 + 8.0 * uv.y + 130.0 * uv.y * uv.y;
    let x = (2. * uv.x - 1.) * (1.26 * z + 1.);
    let p = vec2f(x + channel(4.7 * t) + 0.9 * sin(0.55 * t), z + 4.7 * t);
    let rise = smoothstep(2.4, 14.0, abs(p.x - channel(p.y)));
    let mountains = ridge(p * 0.081 + vec2f(3.2, 1.5));
    let dune = 0.46 * sin(p.x * 0.85 + p.y * 0.51 + sin(p.y * 0.6 + t * 0.43));
    let sand = 0.025 * sin(p.y * 8.0 + mountains * 39. + 2. * sin(p.x * 2.8));
    let y = (0.25 + 0.75 * rise) * (dune + sand)
        + rise * (0.6 + 11.6 * mountains * mountains)
        + 0.5 * mountains + 0.13 * sin(p.y + t);
    let eye = 3.5 + 0.27 * cos(1.3 * t);
    let clip = vec4f(0.8 * x, 1.42 * (y - eye) + 0.17 * z, z - 0.1, z);
    return Vertex(clip, vec3f(x,y,z));
}

@mesh(tileOut) @workgroup_size(64)
fn dunes(@builtin(workgroup_id) id: vec3u, @builtin(local_invocation_index) lane: u32) {
    if lane == 0u {
        tileOut.vertex_count = 64u;
        tileOut.primitive_count = 98u;
    }
    let grid = id.xy * 7u + vec2u(lane % 8u, lane / 8u);
    if id.y == 288u {
        let uv = vec2f(f32(grid.x) / 3584., f32(lane / 8u) / 7.) * 2. - 1.;
        tileOut.vertices[lane] = Vertex(vec4f(uv, 1., 1.), vec3f(uv, -1.));
    } else {
        tileOut.vertices[lane] = land(vec2f(grid) / vec2f(3584., 2016.), clock.x);
    }
    // Two adjacent triangles per cell. Each lane writes one or two primitives.
    for (var i = lane; i < 98u; i += 64u) {
        let cell = i / 2u;
        let base = cell % 7u + (cell / 7u) * 8u;
        let ids = select(vec3u(0, 1, 8), vec3u(1, 9, 8), (i & 1u) != 0u);
        tileOut.primitives[i] = Triangle(ids + base);
    }
    workgroupBarrier();
}

fn sky(screen: vec2f, t: f32) -> vec3f {
    let p = screen * vec2f(1.77778, 1.);
    let disk = length(p - vec2f(0.27, 0.57));
    let cloud = noise(p * vec2f(3., 25.) + vec2f(0.18 * t, 3.3));
    let band = 0.12 * cloud + 0.06 * noise(p * vec2f(6., 10.) - t * 0.04);
    let color = mix(vec3f(1.3,0.46,0.17), vec3f(0.054,0.007,0.22),
                    smoothstep(0.26, 0.94, p.y - band));
    let sun = 1. - smoothstep(0.135, 0.137, disk);
    let haze = vec3f(1.,0.55,0.18) * exp(-4.8 * disk);
    return color + haze + vec3f(2.5,2.1,1.26) * sun;
}

@fragment
fn shade(@location(0) world: vec3f) -> @location(0) vec4f {
    var n = normalize(cross(dpdx(world), dpdy(world)));
    if n.y < 0. { n = -n; }
    var light = vec3f(0.);
    if world.z < 0. {
        light = sky(world.xy, clock.x);
    } else {
        let sun = normalize(vec3f(0.24, 0.234, 1.));
        let eye = vec3f(0., 3.5 + 0.27 * cos(1.3 * clock.x), 0.);
        let view = normalize(eye - world);
        let rim = pow(1. - abs(dot(n,view)), 3.);
        let facing = max(dot(n,sun),0.);
        let gold = vec3f(1.,0.365,0.065);
        let purple = vec3f(0.046,0.015,0.107);
        let blue = vec3f(0.19,0.32,0.61);
        let spec = pow(max(0.,dot(n,normalize(sun + view))),37.);
        let veins = world.y * 4.8 + 0.27 * world.z + 0.1 * world.x - 1.3 * clock.x;
        let glint = pow(max(cos(veins), 0.),18.);
        light = purple + 0.16 * blue * n.y + gold * (1.4 * facing + 2.85 * spec);
        light += vec3f(1., 0.67, 0.25) * glint * (0.06 + 0.38 * rim);
        light += blue * rim * max(-n.x,0.) * 0.37;
        let haze = mix(vec3f(0.53,0.14,0.20), vec3f(1.3,0.51,0.18), smoothstep(15.,125.,world.z));
        light = mix(light, haze, 1. - exp(-0.022 * world.z));
    }
    return vec4f(pow(light / (light + 0.68), vec3f(0.51)), 1.);
}
