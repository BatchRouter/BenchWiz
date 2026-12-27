//! Native Vulkan pipelines. Scene construction happens once before the warmup.
//! The measured passes include traversal, shading and mesh generation.
use super::{Gpu, HEIGHT, Meter, WIDTH};
use wgpu::util::DeviceExt;

mod arcade;

fn clock(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Scene time"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub(super) fn ray(g: &Gpu, m: &Meter) -> Result<f64, String> {
    let device = &g.device;
    if !device
        .features()
        .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
    {
        return Err("Prism Arcade requires Vulkan ray queries.".into());
    }
    let scene = arcade::gallery();
    let triangles = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count: scene.positions.len() as u32,
        index_format: None,
        index_count: None,
        flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
    };
    let limits = device.limits();
    if limits.max_blas_primitive_count < triangles.vertex_count / 3
        || limits.max_blas_geometry_count == 0
        || limits.max_tlas_instance_count == 0
        || limits.max_acceleration_structures_per_shader_stage == 0
    {
        return Err(
            "The Vulkan acceleration structure limits are too low for Prism Arcade.".into(),
        );
    }
    let positions = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Prism Arcade geometry"),
        contents: bytemuck::cast_slice(&scene.positions),
        usage: wgpu::BufferUsages::BLAS_INPUT,
    });
    let normals = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Surface normals and material IDs"),
        contents: bytemuck::cast_slice(&scene.normals),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let flags = wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE;
    let update_mode = wgpu::AccelerationStructureUpdateMode::Build;
    let blas = device.create_blas(
        &wgpu::CreateBlasDescriptor {
            label: Some("Gallery triangles"),
            flags,
            update_mode,
        },
        wgpu::BlasGeometrySizeDescriptors::Triangles {
            descriptors: vec![triangles.clone()],
        },
    );
    let entry = wgpu::BlasBuildEntry {
        blas: &blas,
        geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
            size: &triangles,
            vertex_buffer: &positions,
            first_vertex: 0,
            vertex_stride: 12,
            index_buffer: None,
            first_index: None,
            transform_buffer: None,
            transform_buffer_offset: None,
        }]),
    };
    let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("Prism Arcade"),
        max_instances: 1,
        flags,
        update_mode,
    });
    let identity = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
    tlas[0] = Some(wgpu::TlasInstance::new(&blas, identity, 0, 0xff));
    let mut build = device.create_command_encoder(&Default::default());
    build.build_acceleration_structures([&entry], [&tlas]);
    g.queue.submit([build.finish()]);

    let shader = device.create_shader_module(wgpu::include_wgsl!("optics/prism.wgsl"));
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("Prism Arcade"),
        layout: None,
        module: &shader,
        entry_point: Some("trace"),
        compilation_options: Default::default(),
        cache: None,
    });
    let time = clock(device);
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Prism Arcade"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: time.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: tlas.as_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: normals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&g.view),
            },
        ],
    });
    g.bench(m, true, 1.0, |encoder, t| {
        g.queue.write_buffer(&time, 0, &t.to_ne_bytes());
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(WIDTH.div_ceil(8), HEIGHT.div_ceil(8), 1);
    })
}

pub(super) fn mesh(g: &Gpu, m: &Meter) -> Result<f64, String> {
    let device = &g.device;
    let limits = device.limits();
    if !device
        .features()
        .contains(wgpu::Features::EXPERIMENTAL_MESH_SHADER)
        || limits.max_mesh_output_vertices < 64
        || limits.max_mesh_output_primitives < 98
        || limits.max_mesh_invocations_per_dimension < 64
        || limits.max_mesh_invocations_per_workgroup < 64
        || limits.max_task_mesh_workgroups_per_dimension < 512
        || limits.max_task_mesh_workgroup_total_count < 512 * 289
    {
        return Err(
            "Solar Dunes needs Vulkan mesh shaders with 64 vertices and 98 triangles per group."
                .into(),
        );
    }
    let shader = device.create_shader_module(wgpu::include_wgsl!("optics/dunes.wgsl"));
    let pipeline = device.create_mesh_pipeline(&wgpu::MeshPipelineDescriptor {
        label: Some("Solar Dunes"),
        layout: None,
        task: None,
        mesh: wgpu::MeshState {
            module: &shader,
            entry_point: Some("dunes"),
            compilation_options: Default::default(),
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("shade"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::TextureFormat::Rgba8Unorm.into())],
        }),
        multiview: None,
        cache: None,
    });
    let depth = device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("Solar Dunes depth"),
            size: wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default());
    let time = clock(device);
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Solar Dunes"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: time.as_entire_binding(),
        }],
    });
    g.bench(m, true, 1.0, |encoder, t| {
        g.queue.write_buffer(&time, 0, &t.to_ne_bytes());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Solar Dunes"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &g.view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        // The last row draws sky strips behind the tessellated landscape.
        pass.draw_mesh_tasks(512, 289, 1);
    })
}
