use smoke_settings::{Quality, SimulationOptions};
use wgpu::{
    BindGroup, CommandEncoder, Device, Extent3d, TextureDescriptor, TextureDimension, TextureUsages,
    TextureView, TextureViewDescriptor,
};

use crate::gpu::Gpu;
use crate::parameters::FixedSlot;
use crate::volume_gpu::{VOLUME_FORMAT, VolumeGpu, dispatch3d};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VolumeSizes {
    pub(crate) flow: [u32; 3],
    pub(crate) dye: [u32; 3],
    pub(crate) mip1: [u32; 3],
    pub(crate) mip2: [u32; 3],
}

impl VolumeSizes {
    pub(crate) fn new(size: [u32; 2], options: &SimulationOptions, limit: u32) -> Self {
        let aspect = f64::from(size[0]) / f64::from(size[1]);
        let (base_flow_h, base_dye_h, base_dye_d) = match options.quality {
            Quality::Standard => (76_u32, 200_u32, 60_u32),
            Quality::Fine => (96, 256, 80),
            Quality::Ultra => (112, 320, 104),
        };
        let dye_h_raw = if options.dye_height > 0 {
            options.dye_height.clamp(96, 384)
        } else {
            base_dye_h
        };
        let cap4 = (limit & !3).max(4);
        let flow_h = base_flow_h.min(limit).max(16);
        let flow_w = ((f64::from(flow_h) * aspect).round() as u32).clamp(8, limit);
        let flow_d = ((f64::from(flow_h) * 0.61).round() as u32)
            .max(16)
            .next_multiple_of(2)
            .min(limit);

        let dye_h = dye_h_raw.next_multiple_of(4).min(cap4);
        let dye_w = ((f64::from(dye_h) * aspect).round() as u32)
            .max(8)
            .next_multiple_of(4)
            .min(cap4);
        let dye_d = base_dye_d.next_multiple_of(4).min(cap4);
        let dye = [dye_w, dye_h, dye_d];
        Self {
            flow: [flow_w, flow_h, flow_d],
            dye,
            mip1: dye.map(|v| (v / 2).max(1)),
            mip2: dye.map(|v| (v / 4).max(1)),
        }
    }

    pub(crate) fn depth_extent(self) -> f32 {
        self.flow[2] as f32 / self.flow[1] as f32
    }

    pub(crate) fn flow_scale(self) -> f32 {
        self.flow[1] as f32 / 112.0
    }

    pub(crate) fn dye_scale(self) -> f32 {
        (self.dye[1] as f32 / 200.0).max(1.0)
    }
}

pub(crate) struct VolumeFields {
    pub(crate) sizes: VolumeSizes,
    pub(crate) bindings: VolumeBindings,
    pub(crate) dye_front: usize,
    pub(crate) pressure_front: usize,
    render_mip0: TextureView,
    render_mip1: TextureView,
    render_mip2: TextureView,
    light: TextureView,
}

pub(crate) struct VolumeBindings {
    pub(crate) curl: BindGroup,
    pub(crate) vorticity: BindGroup,
    pub(crate) divergence: BindGroup,
    pub(crate) scale_pressure: [BindGroup; 2],
    pub(crate) pressure: [BindGroup; 2],
    pub(crate) gradient: [BindGroup; 2],
    pub(crate) advect_velocity: BindGroup,
    pub(crate) reverse_dye: BindGroup,
    pub(crate) dye: [VolumeDyeBindings; 2],
    pub(crate) mip1: BindGroup,
    pub(crate) mip2: BindGroup,
    pub(crate) light: BindGroup,
    pub(crate) raymarch: BindGroup,
    pub(crate) clear_targets: [(BindGroup, [u32; 3]); 6],
}

pub(crate) struct VolumeDyeBindings {
    pub(crate) buoyancy: BindGroup,
    pub(crate) advect_forward: BindGroup,
    pub(crate) correct_splat: BindGroup,
    pub(crate) advect_splat: BindGroup,
    pub(crate) prep_render: BindGroup,
}

struct RawVolumes {
    dummy: TextureView,
    velocity: [TextureView; 2],
    pressure: [TextureView; 2],
    dye: [TextureView; 2],
    curl: TextureView,
    divergence: TextureView,
    forward: TextureView,
    reverse: TextureView,
}

impl RawVolumes {
    fn new(device: &Device, sizes: VolumeSizes) -> Self {
        Self {
            dummy: volume_tex(device, "vol dummy", [1, 1, 1]),
            velocity: std::array::from_fn(|_| volume_tex(device, "vol velocity", sizes.flow)),
            pressure: std::array::from_fn(|_| volume_tex(device, "vol pressure", sizes.flow)),
            dye: std::array::from_fn(|_| volume_tex(device, "vol dye", sizes.dye)),
            curl: volume_tex(device, "vol curl", sizes.flow),
            divergence: volume_tex(device, "vol div", sizes.flow),
            forward: volume_tex(device, "vol dye fwd", sizes.dye),
            reverse: volume_tex(device, "vol dye rev", sizes.dye),
        }
    }
}

impl VolumeFields {
    pub(crate) fn new(
        device: &Device,
        sim_gpu: &Gpu,
        vol_gpu: &VolumeGpu,
        sizes: VolumeSizes,
        backdrop: &TextureView,
        room: &TextureView,
    ) -> Self {
        let raw = RawVolumes::new(device, sizes);
        let render_mip0 = volume_tex(device, "vol render mip0", sizes.dye);
        let render_mip1 = volume_tex(device, "vol render mip1", sizes.mip1);
        let render_mip2 = volume_tex(device, "vol render mip2", sizes.mip2);
        let light = volume_tex(device, "vol light", sizes.mip1);
        let mips = [&render_mip0, &render_mip1, &render_mip2, &light];
        let bindings = build_bindings(device, sim_gpu, vol_gpu, sizes, &raw, mips, backdrop, room);
        Self {
            sizes,
            bindings,
            dye_front: 0,
            pressure_front: 0,
            render_mip0,
            render_mip1,
            render_mip2,
            light,
        }
    }

    pub(crate) fn rebuild_raymarch(
        &mut self,
        device: &Device,
        sim_gpu: &Gpu,
        vol_gpu: &VolumeGpu,
        backdrop: &TextureView,
        room: &TextureView,
    ) {
        self.bindings.raymarch = vol_gpu.raymarch_group(
            device,
            sim_gpu,
            [&self.render_mip0, &self.render_mip1, &self.render_mip2, &self.light],
            backdrop,
            room,
        );
    }

    pub(crate) fn clear(&mut self, encoder: &mut CommandEncoder, sim_gpu: &Gpu, vol_gpu: &VolumeGpu) {
        self.dye_front = 0;
        self.pressure_front = 0;
        let zero_offset = FixedSlot::Zero as u32 * sim_gpu.stride;
        for (group, dims) in &self.bindings.clear_targets {
            dispatch3d(encoder, &vol_gpu.pipelines.scale, group, zero_offset, *dims);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_bindings(
    device: &Device,
    sim_gpu: &Gpu,
    vol_gpu: &VolumeGpu,
    sizes: VolumeSizes,
    raw: &RawVolumes,
    [mip0, mip1, mip2, light]: [&TextureView; 4],
    backdrop: &TextureView,
    room: &TextureView,
) -> VolumeBindings {
    let cg = |ins: &[&TextureView], out: &TextureView| {
        vol_gpu.compute_group(device, sim_gpu, &raw.dummy, ins, out)
    };
    let dye_sets = std::array::from_fn(|i| {
        let other = 1 - i;
        VolumeDyeBindings {
            buoyancy: cg(&[&raw.velocity[1], &raw.dye[i]], &raw.velocity[0]),
            advect_forward: cg(&[&raw.velocity[0], &raw.dye[i]], &raw.forward),
            correct_splat: cg(&[&raw.dye[i], &raw.forward, &raw.reverse, &raw.velocity[0]], &raw.dye[other]),
            advect_splat: cg(&[&raw.velocity[0], &raw.dye[i]], &raw.dye[other]),
            prep_render: cg(&[&raw.dye[i], &raw.dye[other], &raw.velocity[0]], mip0),
        }
    });
    let clear_targets = [
        (cg(&[&raw.velocity[1]], &raw.velocity[0]), sizes.flow),
        (cg(&[&raw.pressure[1]], &raw.pressure[0]), sizes.flow),
        (cg(&[&raw.forward], &raw.dye[0]), sizes.dye),
        (cg(&[&raw.forward], &raw.dye[1]), sizes.dye),
        (cg(&[&raw.forward], mip0), sizes.dye),
        (cg(&[mip2], light), sizes.mip1),
    ];
    VolumeBindings {
        curl: cg(&[&raw.velocity[0]], &raw.curl),
        vorticity: cg(&[&raw.velocity[0], &raw.curl], &raw.velocity[1]),
        divergence: cg(&[&raw.velocity[0]], &raw.divergence),
        scale_pressure: [
            cg(&[&raw.pressure[0]], &raw.pressure[1]),
            cg(&[&raw.pressure[1]], &raw.pressure[0]),
        ],
        pressure: [
            cg(&[&raw.pressure[0], &raw.divergence], &raw.pressure[1]),
            cg(&[&raw.pressure[1], &raw.divergence], &raw.pressure[0]),
        ],
        gradient: [
            cg(&[&raw.pressure[0], &raw.velocity[0]], &raw.velocity[1]),
            cg(&[&raw.pressure[1], &raw.velocity[0]], &raw.velocity[1]),
        ],
        advect_velocity: cg(&[&raw.velocity[1], &raw.velocity[1]], &raw.velocity[0]),
        reverse_dye: cg(&[&raw.velocity[0], &raw.forward], &raw.reverse),
        dye: dye_sets,
        mip1: cg(&[mip0], mip1),
        mip2: cg(&[mip1], mip2),
        light: cg(&[mip1, mip2], light),
        raymarch: vol_gpu.raymarch_group(device, sim_gpu, [mip0, mip1, mip2, light], backdrop, room),
        clear_targets,
    }
}

fn volume_tex(device: &Device, label: &str, [width, height, depth]: [u32; 3]) -> TextureView {
    device
        .create_texture(&TextureDescriptor {
            label: Some(label),
            size: Extent3d {
                width,
                height,
                depth_or_array_layers: depth,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D3,
            format: VOLUME_FORMAT,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        })
        .create_view(&TextureViewDescriptor::default())
}
