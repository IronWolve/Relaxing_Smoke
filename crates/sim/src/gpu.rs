use std::borrow::Cow;
use std::num::NonZeroU64;

use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, Buffer, BufferBinding, BufferBindingType,
    BufferDescriptor, BufferUsages, Color, ColorTargetState, ColorWrites, CommandEncoder, Device,
    FilterMode, FragmentState, LoadOp, MipmapFilterMode, Operations, PipelineLayout,
    PipelineLayoutDescriptor, RenderPass, RenderPassColorAttachment, RenderPassDescriptor,
    RenderPipeline, RenderPipelineDescriptor, Sampler, SamplerBindingType, SamplerDescriptor,
    ShaderModuleDescriptor, ShaderSource, ShaderStages, StoreOp, TextureFormat, TextureSampleType,
    TextureView, TextureViewDimension, VertexState,
};

use crate::parameters::{PARAMETER_BYTES, PARAMETER_SLOTS};

pub(crate) const FIELD_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

pub(crate) struct Gpu {
    pub(crate) pipelines: Pipelines,
    pub(crate) params: Buffer,
    pub(crate) stride: u32,
    layout: BindGroupLayout,
    linear: Sampler,
    nearest: Sampler,
}

impl Gpu {
    pub(crate) fn new(device: &Device, output: TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("smoke pass bindings"),
            entries: &pass_layout(),
        });
        let stride =
            PARAMETER_BYTES.next_multiple_of(device.limits().min_uniform_buffer_offset_alignment);
        let params = device.create_buffer(&BufferDescriptor {
            label: Some("smoke pass parameters"),
            size: u64::from(stride * PARAMETER_SLOTS),
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let linear = device.create_sampler(&SamplerDescriptor {
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            ..Default::default()
        });
        let nearest = device.create_sampler(&SamplerDescriptor::default());
        let pipelines = Pipelines::new(device, &layout, output);
        Self {
            pipelines,
            params,
            stride,
            layout,
            linear,
            nearest,
        }
    }

    pub(crate) fn inputs(
        &self,
        device: &Device,
        fallback: &TextureView,
        inputs: &[&TextureView],
    ) -> BindGroup {
        let texture_entry = |slot: usize| BindGroupEntry {
            binding: 3 + slot as u32,
            resource: BindingResource::TextureView(inputs.get(slot).copied().unwrap_or(fallback)),
        };
        device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::Buffer(BufferBinding {
                        buffer: &self.params,
                        offset: 0,
                        size: NonZeroU64::new(PARAMETER_BYTES.into()),
                    }),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Sampler(&self.linear),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::Sampler(&self.nearest),
                },
                texture_entry(0),
                texture_entry(1),
                texture_entry(2),
                texture_entry(3),
            ],
        })
    }
}

fn pass_layout() -> [BindGroupLayoutEntry; 7] {
    let fragment_entry = |binding, ty| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    let texture = BindingType::Texture {
        sample_type: TextureSampleType::Float { filterable: true },
        view_dimension: TextureViewDimension::D2,
        multisampled: false,
    };
    [
        fragment_entry(
            0,
            BindingType::Buffer {
                ty: BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: NonZeroU64::new(PARAMETER_BYTES.into()),
            },
        ),
        fragment_entry(1, BindingType::Sampler(SamplerBindingType::Filtering)),
        fragment_entry(2, BindingType::Sampler(SamplerBindingType::NonFiltering)),
        fragment_entry(3, texture),
        fragment_entry(4, texture),
        fragment_entry(5, texture),
        fragment_entry(6, texture),
    ]
}

pub(crate) struct Pipelines {
    pub(crate) curl: RenderPipeline,
    pub(crate) vorticity: RenderPipeline,
    pub(crate) buoyancy: RenderPipeline,
    pub(crate) divergence: RenderPipeline,
    pub(crate) clear: RenderPipeline,
    pub(crate) pressure: RenderPipeline,
    pub(crate) gradient: RenderPipeline,
    pub(crate) advection: RenderPipeline,
    pub(crate) corrected_transport: RenderPipeline,
    pub(crate) splat: RenderPipeline,
    pub(crate) display: RenderPipeline,
    pub(crate) resample: RenderPipeline,
}

impl Pipelines {
    fn new(device: &Device, bindings: &BindGroupLayout, output: TextureFormat) -> Self {
        let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("smoke pass layout"),
            bind_group_layouts: &[Some(bindings)],
            immediate_size: 0,
        });
        macro_rules! pass {
            ($name:literal, $format:expr) => {
                pipeline(
                    device,
                    &layout,
                    $name,
                    concat!(
                        include_str!("shaders/common.wgsl"),
                        "\n",
                        include_str!(concat!("shaders/", $name, ".wgsl"))
                    ),
                    $format,
                )
            };
            ($name:literal) => {
                pass!($name, FIELD_FORMAT)
            };
        }
        Self {
            curl: pass!("curl"),
            vorticity: pass!("vorticity"),
            buoyancy: pass!("buoyancy"),
            divergence: pass!("divergence"),
            clear: pass!("clear"),
            pressure: pass!("pressure"),
            gradient: pass!("gradient"),
            advection: pass!("advection"),
            corrected_transport: pass!("corrected_transport"),
            splat: pass!("splat"),
            display: pass!("display", output),
            resample: pass!("resample"),
        }
    }
}

fn pipeline(
    device: &Device,
    layout: &PipelineLayout,
    name: &str,
    source: &str,
    format: TextureFormat,
) -> RenderPipeline {
    let module = device.create_shader_module(ShaderModuleDescriptor {
        label: Some(name),
        source: ShaderSource::Wgsl(Cow::Borrowed(source)),
    });
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(name),
        layout: Some(layout),
        vertex: VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(ColorTargetState {
                format,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

pub(crate) fn draw(
    encoder: &mut CommandEncoder,
    target: &TextureView,
    pipeline: &RenderPipeline,
    inputs: &BindGroup,
    offset: u32,
) {
    let mut pass = target_pass(encoder, target);
    paint(&mut pass, pipeline, inputs, offset);
}

pub(crate) fn paint(
    pass: &mut RenderPass<'_>,
    pipeline: &RenderPipeline,
    inputs: &BindGroup,
    offset: u32,
) {
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, inputs, &[offset]);
    pass.draw(0..3, 0..1);
}

pub(crate) fn target_pass<'a>(
    encoder: &'a mut CommandEncoder,
    target: &TextureView,
) -> RenderPass<'a> {
    encoder.begin_render_pass(&RenderPassDescriptor {
        color_attachments: &[Some(RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(Color::TRANSPARENT),
                store: StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}
