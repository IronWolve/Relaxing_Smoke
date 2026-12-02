use std::borrow::Cow;
use std::num::NonZeroU64;

use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, Buffer, BufferBinding, BufferBindingType,
    BufferDescriptor, BufferUsages, Color, ColorTargetState, ColorWrites, CommandEncoder, Device,
    FilterMode, FragmentState, LoadOp, LoadOpDontCare, MipmapFilterMode, Operations,
    PipelineLayout, PipelineLayoutDescriptor, RenderPass, RenderPassColorAttachment,
    RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor, Sampler, SamplerBindingType,
    SamplerDescriptor, ShaderModuleDescriptor, ShaderSource, ShaderStages, StoreOp, TextureFormat,
    TextureSampleType, TextureView, TextureViewDimension, VertexState,
};

use crate::parameters::{PARAMETER_BYTES, PARAMETER_SLOTS};

pub(crate) const SCALAR_FORMAT: TextureFormat = TextureFormat::R16Float;
pub(crate) const VECTOR_FORMAT: TextureFormat = TextureFormat::Rg16Float;
pub(crate) const DYE_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
pub(crate) const BACKDROP_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

pub(crate) struct Gpu {
    pub(crate) pipelines: Pipelines,
    pub(crate) params: Buffer,
    pub(crate) stride: u32,
    pub(crate) linear: Sampler,
    pub(crate) nearest: Sampler,
    layout: BindGroupLayout,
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
    pub(crate) advect_velocity: RenderPipeline,
    pub(crate) advect_dye: RenderPipeline,
    pub(crate) corrected_transport: RenderPipeline,
    pub(crate) splat: RenderPipeline,
    pub(crate) broad: RenderPipeline,
    pub(crate) backdrop: RenderPipeline,
    pub(crate) display: RenderPipeline,
    pub(crate) resample_scalar: RenderPipeline,
    pub(crate) resample_vector: RenderPipeline,
    pub(crate) resample_dye: RenderPipeline,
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
        }
        Self {
            curl: pass!("curl", VECTOR_FORMAT),
            vorticity: pass!("vorticity", VECTOR_FORMAT),
            buoyancy: pass!("buoyancy", VECTOR_FORMAT),
            divergence: pass!("divergence", SCALAR_FORMAT),
            clear: pass!("clear", SCALAR_FORMAT),
            pressure: pass!("pressure", SCALAR_FORMAT),
            gradient: pass!("gradient", VECTOR_FORMAT),
            advect_velocity: pass!("advection", VECTOR_FORMAT),
            advect_dye: pass!("advection", DYE_FORMAT),
            corrected_transport: pass!("corrected_transport", DYE_FORMAT),
            splat: pass!("splat", DYE_FORMAT),
            broad: pass!("broad", SCALAR_FORMAT),
            backdrop: pass!("backdrop", BACKDROP_FORMAT),
            display: pass!("display", output),
            resample_scalar: pass!("resample", SCALAR_FORMAT),
            resample_vector: pass!("resample", VECTOR_FORMAT),
            resample_dye: pass!("resample", DYE_FORMAT),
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
    // Every fullscreen pass draws an oversized triangle with blending off and all channels written.
    let load = LoadOp::DontCare(unsafe { LoadOpDontCare::enabled() });
    let mut pass = render_pass(encoder, target, load);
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

pub(crate) fn clear_pass<'a>(
    encoder: &'a mut CommandEncoder,
    target: &TextureView,
) -> RenderPass<'a> {
    render_pass(encoder, target, LoadOp::Clear(Color::TRANSPARENT))
}

fn render_pass<'a>(
    encoder: &'a mut CommandEncoder,
    target: &TextureView,
    load: LoadOp<Color>,
) -> RenderPass<'a> {
    encoder.begin_render_pass(&RenderPassDescriptor {
        color_attachments: &[Some(RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load,
                store: StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}
