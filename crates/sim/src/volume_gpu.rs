use std::borrow::Cow;
use std::num::NonZeroU64;

use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, BufferBinding, BufferBindingType,
    ColorTargetState, ColorWrites, CommandEncoder, ComputePassDescriptor, ComputePipeline,
    ComputePipelineDescriptor, Device, FragmentState, PipelineLayout, PipelineLayoutDescriptor,
    RenderPipeline, RenderPipelineDescriptor, SamplerBindingType, ShaderModule,
    ShaderModuleDescriptor, ShaderSource, ShaderStages, StorageTextureAccess, TextureFormat,
    TextureSampleType, TextureView, TextureViewDimension, VertexState,
};

use crate::gpu::Gpu;
use crate::parameters::PARAMETER_BYTES;

pub(crate) const VOLUME_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

pub(crate) struct VolumeGpu {
    pub(crate) pipelines: VolumePipelines,
    compute_layout: BindGroupLayout,
    raymarch_layout: BindGroupLayout,
}

pub(crate) struct VolumePipelines {
    pub(crate) curl: ComputePipeline,
    pub(crate) vorticity: ComputePipeline,
    pub(crate) buoyancy: ComputePipeline,
    pub(crate) divergence: ComputePipeline,
    pub(crate) scale: ComputePipeline,
    pub(crate) pressure: ComputePipeline,
    pub(crate) gradient: ComputePipeline,
    pub(crate) advect: ComputePipeline,
    pub(crate) correct_splat: ComputePipeline,
    pub(crate) advect_splat: ComputePipeline,
    pub(crate) prep_dye: ComputePipeline,
    pub(crate) mip: ComputePipeline,
    pub(crate) light: ComputePipeline,
    pub(crate) raymarch: RenderPipeline,
}

impl VolumeGpu {
    pub(crate) fn new(device: &Device, output: TextureFormat) -> Self {
        let compute_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("volume compute bindings"),
            entries: &compute_entries(),
        });
        let raymarch_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("volume raymarch bindings"),
            entries: &raymarch_entries(),
        });
        let pipelines = VolumePipelines::new(device, &compute_layout, &raymarch_layout, output);
        Self {
            pipelines,
            compute_layout,
            raymarch_layout,
        }
    }

    pub(crate) fn compute_group(
        &self,
        device: &Device,
        sim_gpu: &Gpu,
        fallback: &TextureView,
        inputs: &[&TextureView],
        output: &TextureView,
    ) -> BindGroup {
        let tex_entry = |slot: usize| BindGroupEntry {
            binding: 3 + slot as u32,
            resource: BindingResource::TextureView(inputs.get(slot).copied().unwrap_or(fallback)),
        };
        device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.compute_layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::Buffer(BufferBinding {
                        buffer: &sim_gpu.params,
                        offset: 0,
                        size: NonZeroU64::new(PARAMETER_BYTES.into()),
                    }),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Sampler(&sim_gpu.linear),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::Sampler(&sim_gpu.nearest),
                },
                tex_entry(0),
                tex_entry(1),
                tex_entry(2),
                tex_entry(3),
                BindGroupEntry {
                    binding: 7,
                    resource: BindingResource::TextureView(output),
                },
            ],
        })
    }

    pub(crate) fn raymarch_group(
        &self,
        device: &Device,
        sim_gpu: &Gpu,
        [mip0, mip1, mip2, light]: [&TextureView; 4],
        backdrop: &TextureView,
        room: &TextureView,
    ) -> BindGroup {
        let views = [mip0, mip1, mip2, light, backdrop, room];
        let mut entries = Vec::with_capacity(8);
        entries.push(BindGroupEntry {
            binding: 0,
            resource: BindingResource::Buffer(BufferBinding {
                buffer: &sim_gpu.params,
                offset: 0,
                size: NonZeroU64::new(PARAMETER_BYTES.into()),
            }),
        });
        entries.push(BindGroupEntry {
            binding: 1,
            resource: BindingResource::Sampler(&sim_gpu.linear),
        });
        for (idx, view) in views.into_iter().enumerate() {
            entries.push(BindGroupEntry {
                binding: 2 + idx as u32,
                resource: BindingResource::TextureView(view),
            });
        }
        device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.raymarch_layout,
            entries: &entries,
        })
    }
}

impl VolumePipelines {
    fn new(
        device: &Device,
        compute_bindings: &BindGroupLayout,
        raymarch_bindings: &BindGroupLayout,
        output: TextureFormat,
    ) -> Self {
        let compute_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("volume compute layout"),
            bind_group_layouts: &[Some(compute_bindings)],
            immediate_size: 0,
        });
        let flow_mod = shader_module(
            device,
            "volume flow",
            concat!(
                include_str!("shaders/vol_common.wgsl"),
                "\n",
                include_str!("shaders/vol_flow.wgsl"),
            ),
        );
        let dye_mod = shader_module(
            device,
            "volume dye",
            concat!(
                include_str!("shaders/vol_common.wgsl"),
                "\n",
                include_str!("shaders/vol_dye.wgsl"),
            ),
        );
        let raymarch = raymarch_pipeline(device, raymarch_bindings, output);
        Self {
            curl: compute_pipeline(device, &compute_layout, &flow_mod, "curl3d"),
            vorticity: compute_pipeline(device, &compute_layout, &flow_mod, "vorticity3d"),
            buoyancy: compute_pipeline(device, &compute_layout, &flow_mod, "buoyancy3d"),
            divergence: compute_pipeline(device, &compute_layout, &flow_mod, "divergence3d"),
            scale: compute_pipeline(device, &compute_layout, &flow_mod, "scale3d"),
            pressure: compute_pipeline(device, &compute_layout, &flow_mod, "pressure3d"),
            gradient: compute_pipeline(device, &compute_layout, &flow_mod, "gradient3d"),
            advect: compute_pipeline(device, &compute_layout, &flow_mod, "advect3d"),
            correct_splat: compute_pipeline(device, &compute_layout, &dye_mod, "correct_splat3d"),
            advect_splat: compute_pipeline(device, &compute_layout, &dye_mod, "advect_splat3d"),
            prep_dye: compute_pipeline(device, &compute_layout, &dye_mod, "prep_dye3d"),
            mip: compute_pipeline(device, &compute_layout, &dye_mod, "mip3d"),
            light: compute_pipeline(device, &compute_layout, &dye_mod, "light3d"),
            raymarch,
        }
    }
}

fn shader_module(device: &Device, label: &str, source: &'static str) -> ShaderModule {
    device.create_shader_module(ShaderModuleDescriptor {
        label: Some(label),
        source: ShaderSource::Wgsl(Cow::Borrowed(source)),
    })
}

fn compute_pipeline(
    device: &Device,
    layout: &PipelineLayout,
    module: &ShaderModule,
    entry: &str,
) -> ComputePipeline {
    device.create_compute_pipeline(&ComputePipelineDescriptor {
        label: Some(entry),
        layout: Some(layout),
        module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

fn raymarch_pipeline(
    device: &Device,
    bindings: &BindGroupLayout,
    output: TextureFormat,
) -> RenderPipeline {
    let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some("volume raymarch layout"),
        bind_group_layouts: &[Some(bindings)],
        immediate_size: 0,
    });
    let module = shader_module(device, "vol_raymarch", include_str!("shaders/vol_raymarch.wgsl"));
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("vol_raymarch"),
        layout: Some(&layout),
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
                format: output,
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

fn compute_entries() -> [BindGroupLayoutEntry; 8] {
    let entry = |binding, ty| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::COMPUTE,
        ty,
        count: None,
    };
    let tex3d = BindingType::Texture {
        sample_type: TextureSampleType::Float { filterable: true },
        view_dimension: TextureViewDimension::D3,
        multisampled: false,
    };
    [
        entry(
            0,
            BindingType::Buffer {
                ty: BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: NonZeroU64::new(PARAMETER_BYTES.into()),
            },
        ),
        entry(1, BindingType::Sampler(SamplerBindingType::Filtering)),
        entry(2, BindingType::Sampler(SamplerBindingType::NonFiltering)),
        entry(3, tex3d),
        entry(4, tex3d),
        entry(5, tex3d),
        entry(6, tex3d),
        entry(
            7,
            BindingType::StorageTexture {
                access: StorageTextureAccess::WriteOnly,
                format: VOLUME_FORMAT,
                view_dimension: TextureViewDimension::D3,
            },
        ),
    ]
}

fn raymarch_entries() -> [BindGroupLayoutEntry; 8] {
    let entry = |binding, ty| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    let tex3d = BindingType::Texture {
        sample_type: TextureSampleType::Float { filterable: true },
        view_dimension: TextureViewDimension::D3,
        multisampled: false,
    };
    let tex2d = BindingType::Texture {
        sample_type: TextureSampleType::Float { filterable: true },
        view_dimension: TextureViewDimension::D2,
        multisampled: false,
    };
    [
        entry(
            0,
            BindingType::Buffer {
                ty: BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: NonZeroU64::new(PARAMETER_BYTES.into()),
            },
        ),
        entry(1, BindingType::Sampler(SamplerBindingType::Filtering)),
        entry(2, tex3d),
        entry(3, tex3d),
        entry(4, tex3d),
        entry(5, tex3d),
        entry(6, tex2d),
        entry(7, tex2d),
    ]
}

pub(crate) fn dispatch3d(
    encoder: &mut CommandEncoder,
    pipeline: &ComputePipeline,
    inputs: &BindGroup,
    offset: u32,
    dims: [u32; 3],
) {
    let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
        label: None,
        timestamp_writes: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, inputs, &[offset]);
    pass.dispatch_workgroups(
        dims[0].div_ceil(8),
        dims[1].div_ceil(8),
        dims[2].div_ceil(4),
    );
}
