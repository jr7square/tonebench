//! Pipelines, textures and buffers.

use eframe::wgpu;
use glam::IVec2;

use super::build::{Instance, Shader};

/// Linear light, with room above white for highlights.
const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const MASK: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
const DETAIL_SIZE: u32 = 512;
const DETAIL_LAYERS: u32 = 3;
const POST_SIZE: u64 = 32;

const BOARD_WGSL: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/body.wgsl"),
    include_str!("shaders/parts.wgsl"),
    include_str!("shaders/ground.wgsl"),
    include_str!("shaders/cable.wgsl"),
    include_str!("shaders/print.wgsl"),
    include_str!("shaders/trace.wgsl"),
);

const POST_WGSL: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/post.wgsl"),
);
/// Tiles in `GRID` in `post.wgsl`.
pub(super) const PRESENT_TILES: u32 = 24 * 12;

pub(super) struct Pipelines {
    pub target: wgpu::TextureFormat,
    pub board: wgpu::RenderPipeline,
    pub layer: wgpu::RenderPipeline,
    pub present: wgpu::RenderPipeline,
    pub cable_shadow: wgpu::RenderPipeline,
    /// Shadows keep what they fall on marked as table or gear, except in a layer,
    /// where they need opacity of their own.
    shadow: wgpu::RenderPipeline,
    layer_shadow: wgpu::RenderPipeline,
    cable: wgpu::RenderPipeline,
    body: wgpu::RenderPipeline,
    print: wgpu::RenderPipeline,
    trace: wgpu::RenderPipeline,
    glow: wgpu::RenderPipeline,
    part: wgpu::RenderPipeline,
    pub art: wgpu::RenderPipeline,
    /// The three textures of a piece of art.
    pub art_views: wgpu::BindGroupLayout,
    resources: wgpu::BindGroupLayout,
    source: wgpu::BindGroupLayout,
    mask: wgpu::BindGroupLayout,
}

impl Pipelines {
    pub fn new(device: &wgpu::Device, target: wgpu::TextureFormat) -> Self {
        let resources = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("board resources"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                texture_entry(1, wgpu::TextureViewDimension::D2Array),
                sampler_entry(2),
                texture_entry(3, wgpu::TextureViewDimension::D2),
                sampler_entry(4),
            ],
        });
        let source = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("board layer"),
            entries: &[
                texture_entry(0, wgpu::TextureViewDimension::D2),
                sampler_entry(1),
                uniform_entry(2, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let mask = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cable shadows"),
            entries: &[texture_entry(0, wgpu::TextureViewDimension::D2)],
        });
        let art_views = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("board art"),
            entries: &[0, 1, 2].map(|i| texture_entry(i, wgpu::TextureViewDimension::D2)),
        });
        let module = |label, source: &'static str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let board = module("board", BOARD_WGSL);
        let post = module("board post", POST_WGSL);
        let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let most = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        let strip = wgpu::PrimitiveTopology::TriangleStrip;
        let list = wgpu::PrimitiveTopology::TriangleList;
        let shape = |vertex, fragment| {
            pipeline(
                device,
                &board,
                &[Some(&resources)],
                [vertex, fragment],
                true,
                strip,
                LIGHT,
                over,
            )
        };
        let shadow = |alpha| {
            let color = wgpu::BlendComponent::OVER;
            pipeline(
                device,
                &board,
                &[Some(&resources)],
                ["vs_shadow", "fs_shadow"],
                true,
                strip,
                LIGHT,
                Some(wgpu::BlendState { color, alpha }),
            )
        };
        Self {
            target,
            board: pipeline(
                device,
                &board,
                &[Some(&resources), Some(&mask)],
                ["vs_board", "fs_board"],
                true,
                strip,
                LIGHT,
                None,
            ),
            layer: pipeline(
                device,
                &post,
                &[Some(&resources), Some(&source)],
                ["vs_screen", "fs_layer"],
                true,
                list,
                LIGHT,
                over,
            ),
            present: pipeline(
                device,
                &post,
                &[Some(&resources), Some(&source)],
                ["vs_present", "fs_present"],
                false,
                strip,
                target,
                None,
            ),
            shadow: shadow(wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                ..wgpu::BlendComponent::OVER
            }),
            layer_shadow: shadow(wgpu::BlendComponent::OVER),
            cable_shadow: pipeline(
                device,
                &board,
                &[Some(&resources)],
                ["vs_cable_shadow", "fs_cable_shadow"],
                true,
                strip,
                MASK,
                Some(wgpu::BlendState {
                    color: most,
                    alpha: most,
                }),
            ),
            cable: shape("vs_cable", "fs_cable"),
            body: shape("vs_body", "fs_body"),
            print: shape("vs_print", "fs_print"),
            trace: shape("vs_trace", "fs_trace"),
            glow: shape("vs_glow", "fs_glow"),
            part: shape("vs_part", "fs_part"),
            art: pipeline(
                device,
                &board,
                &[Some(&resources), Some(&art_views)],
                ["vs_art", "fs_art"],
                true,
                strip,
                LIGHT,
                over,
            ),
            art_views,
            resources,
            source,
            mask,
        }
    }

    pub fn shape(&self, shader: Shader, in_layer: bool) -> &wgpu::RenderPipeline {
        match shader {
            Shader::Shadow if in_layer => &self.layer_shadow,
            Shader::Shadow => &self.shadow,
            Shader::Cable => &self.cable,
            Shader::Body => &self.body,
            Shader::Print => &self.print,
            Shader::Trace => &self.trace,
            Shader::Glow => &self.glow,
            Shader::Part => &self.part,
        }
    }

    pub fn bind_resources(
        &self,
        device: &wgpu::Device,
        frame: &wgpu::Buffer,
        detail: &wgpu::Texture,
        glyphs: &wgpu::Texture,
    ) -> wgpu::BindGroup {
        let detail = detail.create_view(&wgpu::TextureViewDescriptor::default());
        let glyphs = glyphs.create_view(&wgpu::TextureViewDescriptor::default());
        let tiled = sampler(device, wgpu::AddressMode::Repeat);
        let clamped = sampler(device, wgpu::AddressMode::ClampToEdge);
        bind(
            device,
            &self.resources,
            [
                frame.as_entire_binding(),
                wgpu::BindingResource::TextureView(&detail),
                wgpu::BindingResource::Sampler(&tiled),
                wgpu::BindingResource::TextureView(&glyphs),
                wgpu::BindingResource::Sampler(&clamped),
            ],
        )
    }
}

/// An offscreen picture. Only its top left corner may be in use, so that
/// resizing a window does not allocate every frame.
pub(super) struct Target {
    capacity: [u32; 2],
    pub used: [u32; 2],
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    post: wgpu::Buffer,
    /// For reading the picture back.
    pub source: wgpu::BindGroup,
}

impl Target {
    pub fn new(device: &wgpu::Device, pipelines: &Pipelines, size: [u32; 2]) -> Self {
        let limit = device.limits().max_texture_dimension_2d;
        let capacity = size.map(|v| v.next_multiple_of(256).min(limit));
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("board picture"),
            size: wgpu::Extent3d {
                width: capacity[0],
                height: capacity[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: LIGHT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let post = uniform_buffer(device, "board post", POST_SIZE);
        let clamped = sampler(device, wgpu::AddressMode::ClampToEdge);
        let source = bind(
            device,
            &pipelines.source,
            [
                wgpu::BindingResource::TextureView(&view),
                wgpu::BindingResource::Sampler(&clamped),
                post.as_entire_binding(),
            ],
        );
        Self {
            capacity,
            used: [0, 0],
            texture,
            view,
            post,
            source,
        }
    }

    /// Whether a picture of this size can be drawn without wasting much memory.
    pub fn fits(&self, size: [u32; 2]) -> bool {
        (0..2).all(|i| size[i] <= self.capacity[i] && self.capacity[i] <= size[i] * 2 + 256)
    }

    pub fn resize(&mut self, queue: &wgpu::Queue, size: [u32; 2], encode: bool) {
        if self.used == size {
            return;
        }
        self.used = size;
        let ratio = |i: usize, texels: f32| (size[i] as f32 - texels) / self.capacity[i] as f32;
        let encode = f32::from(u8::from(encode));
        // Matches `Post` in `post.wgsl`.
        let post = [
            ratio(0, 0.0),
            ratio(1, 0.0),
            ratio(0, 0.5),
            ratio(1, 0.5),
            encode,
            0.0,
            0.0,
            0.0,
        ];
        queue.write_buffer(&self.post, 0, bytemuck::cast_slice(&post));
    }

    /// Copies this picture into one of the same size, moved right and down.
    pub fn copy_shifted(&self, encoder: &mut wgpu::CommandEncoder, to: &Self, shift: IVec2) {
        let origin = |shift: IVec2| wgpu::Origin3d {
            x: shift.x.max(0).unsigned_abs(),
            y: shift.y.max(0).unsigned_abs(),
            z: 0,
        };
        fn place(target: &Target, origin: wgpu::Origin3d) -> wgpu::TexelCopyTextureInfo<'_> {
            wgpu::TexelCopyTextureInfo {
                origin,
                ..target.texture.as_image_copy()
            }
        }
        encoder.copy_texture_to_texture(
            place(self, origin(-shift)),
            place(to, origin(shift)),
            wgpu::Extent3d {
                width: self.used[0] - shift.x.unsigned_abs(),
                height: self.used[1] - shift.y.unsigned_abs(),
                depth_or_array_layers: 1,
            },
        );
    }

    /// Starts drawing, limited to a left, top, width and height.
    pub fn begin<'a>(
        &self,
        encoder: &'a mut wgpu::CommandEncoder,
        load: wgpu::LoadOp<wgpu::Color>,
        [x, y, columns, rows]: [u32; 4],
    ) -> wgpu::RenderPass<'a> {
        let mut pass = begin_pass(encoder, &self.view, load);
        let [width, height] = self.used;
        pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
        pass.set_scissor_rect(x, y, columns, rows);
        pass
    }
}

/// How much cables darken the board, at half the picture's resolution.
pub(super) struct Mask {
    capacity: [u32; 2],
    view: wgpu::TextureView,
    pub source: wgpu::BindGroup,
}

impl Mask {
    pub fn new(device: &wgpu::Device, pipelines: &Pipelines, picture: [u32; 2]) -> Self {
        let capacity = picture.map(|v| v.div_ceil(2).next_multiple_of(128));
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cable shadows"),
            size: wgpu::Extent3d {
                width: capacity[0],
                height: capacity[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: MASK,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let binding = [wgpu::BindingResource::TextureView(&view)];
        let source = bind(device, &pipelines.mask, binding);
        Self {
            capacity,
            view,
            source,
        }
    }

    pub fn fits(&self, picture: [u32; 2]) -> bool {
        (0..2).all(|i| {
            picture[i].div_ceil(2) <= self.capacity[i] && self.capacity[i] <= picture[i] + 128
        })
    }

    pub fn begin<'a>(
        &self,
        encoder: &'a mut wgpu::CommandEncoder,
        picture: [u32; 2],
    ) -> wgpu::RenderPass<'a> {
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        let mut pass = begin_pass(encoder, &self.view, clear);
        let [width, height] = picture.map(|v| v as f32 / 2.0);
        pass.set_viewport(0.0, 0.0, width, height, 0.0, 1.0);
        pass
    }
}

/// Draws the tiling noise the materials are made from.
pub(super) fn bake_detail(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::Texture {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let levels = DETAIL_SIZE.ilog2() + 1;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("board detail"),
        size: wgpu::Extent3d {
            width: DETAIL_SIZE,
            height: DETAIL_SIZE,
            depth_or_array_layers: DETAIL_LAYERS,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("board bake"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shaders/bake.wgsl").into()),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("board bake"),
        entries: &[texture_entry(0, wgpu::TextureViewDimension::D2)],
    });
    let make = |fragment| {
        let list = wgpu::PrimitiveTopology::TriangleList;
        pipeline(
            device,
            &module,
            &[Some(&layout)],
            ["vs_bake", fragment],
            false,
            list,
            format,
            None,
        )
    };
    let (fill, halve) = (make("fs_bake"), make("fs_halve"));
    let view = |layer, level| {
        texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2),
            base_mip_level: level,
            mip_level_count: Some(1),
            base_array_layer: layer,
            array_layer_count: Some(1),
            ..Default::default()
        })
    };
    let unused = device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("board bake input"),
            size: wgpu::Extent3d::default(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default());

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for layer in 0..DETAIL_LAYERS {
        for level in 0..levels {
            let source = level.checked_sub(1).map(|above| view(layer, above));
            let source = source.as_ref().unwrap_or(&unused);
            let group = bind(
                device,
                &layout,
                [wgpu::BindingResource::TextureView(source)],
            );
            let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
            let into = view(layer, level);
            let mut pass = begin_pass(&mut encoder, &into, clear);
            pass.set_pipeline(if level == 0 { &fill } else { &halve });
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, layer..layer + 1);
        }
    }
    queue.submit([encoder.finish()]);
    texture
}

pub(super) fn uniform_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub(super) fn instance_buffer(device: &wgpu::Device, count: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("board instances"),
        size: count * size_of::<Instance>() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn begin_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("board"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

#[expect(clippy::too_many_arguments, reason = "one call site per pipeline")]
fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    groups: &[Option<&wgpu::BindGroupLayout>],
    [vertex, fragment]: [&str; 2],
    instanced: bool,
    topology: wgpu::PrimitiveTopology,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(vertex),
        bind_group_layouts: groups,
        immediate_size: 0,
    });
    let attributes = wgpu::vertex_attr_array![
        0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4
    ];
    let instances = [Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<Instance>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &attributes,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fragment),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vertex),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: if instanced { &instances } else { &[] },
        },
        primitive: wgpu::PrimitiveState {
            topology,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fragment),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn sampler(device: &wgpu::Device, address: wgpu::AddressMode) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("board"),
        address_mode_u: address,
        address_mode_v: address,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    })
}

pub(super) fn bind<const N: usize>(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    resources: [wgpu::BindingResource<'_>; N],
) -> wgpu::BindGroup {
    let mut binding = 0;
    let entries = resources.map(|resource| {
        let entry = wgpu::BindGroupEntry { binding, resource };
        binding += 1;
        entry
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("board"),
        layout,
        entries: &entries,
    })
}

pub(super) fn bind_views<const N: usize>(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    views: &[wgpu::TextureView; N],
) -> wgpu::BindGroup {
    let views = views.each_ref();
    bind(
        device,
        layout,
        views.map(wgpu::BindingResource::TextureView),
    )
}

pub(super) fn uniform_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn texture_entry(
    binding: u32,
    view_dimension: wgpu::TextureViewDimension,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}
