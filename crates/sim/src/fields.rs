use smoke_settings::SimulationOptions;
use wgpu::{
    BindGroup, CommandEncoder, Device, Extent3d, Queue, TextureDescriptor, TextureDimension,
    TextureFormat, TextureUsages, TextureView, TextureViewDescriptor,
};

use crate::gpu::{
    BACKDROP_FORMAT, DYE_FORMAT, Gpu, SCALAR_FORMAT, VECTOR_FORMAT, clear_pass, draw,
};
use crate::parameters::{FixedSlot, Parameters};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GridSizes {
    pub(crate) flow: [u32; 2],
    pub(crate) dye: [u32; 2],
}

impl GridSizes {
    pub(crate) fn new(size: [u32; 2], options: &SimulationOptions, limit: u32) -> Self {
        let aspect = f64::from(size[0]) / f64::from(size[1]);
        let dimensions = |height: u32| {
            let width = (f64::from(height) * aspect).round() as u32;
            [width.clamp(1, limit), height.min(limit)]
        };
        let dye_height = options.effective_dye_height(size[1]);
        Self {
            flow: dimensions(options.effective_sim_height()),
            dye: dimensions(dye_height),
        }
    }
}

pub(crate) struct Fields {
    pub(crate) grids: GridSizes,
    pub(crate) backdrop_size: [u32; 2],
    pub(crate) velocity: [TextureView; 2],
    pub(crate) pressure: [TextureView; 2],
    pub(crate) dye: [TextureView; 3],
    pub(crate) curl: TextureView,
    pub(crate) divergence: TextureView,
    pub(crate) forward: TextureView,
    pub(crate) reverse: TextureView,
    pub(crate) broad: TextureView,
    pub(crate) backdrop: TextureView,
    pub(crate) bindings: Bindings,
    pub(crate) dye_front: usize,
    pub(crate) pressure_front: usize,
}

impl Fields {
    pub(crate) fn new(
        device: &Device,
        gpu: &Gpu,
        photo: &TextureView,
        grids: GridSizes,
        backdrop_size: [u32; 2],
    ) -> Self {
        let velocity =
            std::array::from_fn(|_| field(device, "velocity", grids.flow, VECTOR_FORMAT));
        let pressure =
            std::array::from_fn(|_| field(device, "pressure", grids.flow, SCALAR_FORMAT));
        let dye = std::array::from_fn(|_| field(device, "dye", grids.dye, DYE_FORMAT));
        let curl = field(device, "curl", grids.flow, VECTOR_FORMAT);
        let divergence = field(device, "divergence", grids.flow, SCALAR_FORMAT);
        let forward = field(device, "dye forward", grids.dye, DYE_FORMAT);
        let reverse = field(device, "dye reverse", grids.dye, DYE_FORMAT);
        let broad = field(device, "smoke broad", grids.dye, SCALAR_FORMAT);
        let backdrop = field(device, "room backdrop", backdrop_size, BACKDROP_FORMAT);
        let inputs = |views: &[&TextureView]| gpu.inputs(device, photo, views);
        let bindings = Bindings {
            velocity: inputs(&[&velocity[0]]),
            vorticity: inputs(&[&velocity[0], &curl]),
            pressure: std::array::from_fn(|i| inputs(&[&pressure[i], &divergence])),
            gradient: std::array::from_fn(|i| inputs(&[&pressure[i], &velocity[0]])),
            advect_velocity: inputs(&[&velocity[1], &velocity[1]]),
            reverse: inputs(&[&velocity[0], &forward]),
            backdrop: inputs(&[photo]),
            dye: std::array::from_fn(|i| DyeBindings {
                buoyancy: inputs(&[&velocity[1], &dye[i]]),
                advection: inputs(&[&velocity[0], &dye[i]]),
                correction: inputs(&[&dye[i], &forward, &reverse, &velocity[0]]),
                splat: inputs(&[&dye[previous_dye(i)]]),
                broad: inputs(&[&dye[i], &dye[previous_dye(i)], &velocity[0], photo]),
                display: inputs(&[&dye[i], &broad, &backdrop, photo]),
            }),
        };
        Self {
            grids,
            backdrop_size,
            velocity,
            pressure,
            dye,
            curl,
            divergence,
            forward,
            reverse,
            broad,
            backdrop,
            bindings,
            dye_front: 0,
            pressure_front: 0,
        }
    }

    pub(crate) fn rebuild_backdrop(
        &mut self,
        device: &Device,
        gpu: &Gpu,
        photo: &TextureView,
        size: [u32; 2],
    ) {
        if self.backdrop_size != size {
            self.backdrop = field(device, "room backdrop", size, BACKDROP_FORMAT);
            self.backdrop_size = size;
        }
        self.bindings.backdrop = gpu.inputs(device, photo, &[photo]);
        for i in 0..3 {
            self.bindings.dye[i].broad = gpu.inputs(
                device,
                photo,
                &[
                    &self.dye[i],
                    &self.dye[previous_dye(i)],
                    &self.velocity[0],
                    photo,
                ],
            );
            self.bindings.dye[i].display = gpu.inputs(
                device,
                photo,
                &[&self.dye[i], &self.broad, &self.backdrop, photo],
            );
        }
    }

    pub(crate) fn clear(&mut self, encoder: &mut CommandEncoder) {
        self.dye_front = 0;
        self.pressure_front = 0;
        for target in [
            &self.velocity[0],
            &self.pressure[0],
            &self.dye[0],
            &self.dye[1],
            &self.broad,
        ] {
            drop(clear_pass(encoder, target));
        }
    }

    pub(crate) fn resample_from(
        &self,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        gpu: &Gpu,
        params: &mut Parameters,
        photo: &TextureView,
        old: &Self,
    ) {
        let scale =
            std::array::from_fn::<_, 2, _>(|i| self.grids.flow[i] as f32 / old.grids.flow[i] as f32);
        params.resize(FixedSlot::ResampleVelocity as u32 + 1);
        params.set(FixedSlot::ResampleUnit as u32, &[[1.0; 4]]);
        params.set(
            FixedSlot::ResampleVelocity as u32,
            &[[scale[0], scale[1], 1.0, 1.0]],
        );
        params.upload_range(
            queue,
            gpu,
            FixedSlot::ResampleUnit as u32,
            FixedSlot::ResampleVelocity as u32 + 1,
        );
        let unit = FixedSlot::ResampleUnit as u32 * gpu.stride;
        let vel_offset = FixedSlot::ResampleVelocity as u32 * gpu.stride;
        let vel_in = gpu.inputs(device, photo, &[&old.velocity[0]]);
        draw(
            encoder,
            &self.velocity[0],
            &gpu.pipelines.resample_vector,
            &vel_in,
            vel_offset,
        );
        let pres_in = gpu.inputs(device, photo, &[&old.pressure[old.pressure_front]]);
        draw(
            encoder,
            &self.pressure[0],
            &gpu.pipelines.resample_scalar,
            &pres_in,
            unit,
        );
        for (source, target) in [
            (&old.dye[old.dye_front], &self.dye[0]),
            (&old.dye[previous_dye(old.dye_front)], &self.dye[1]),
        ] {
            let dye_in = gpu.inputs(device, photo, &[source]);
            draw(encoder, target, &gpu.pipelines.resample_dye, &dye_in, unit);
        }
    }
}

// Two writes per step into a ring of three preserve a whole previous step for display.
pub(crate) fn previous_dye(front: usize) -> usize {
    (front + 1) % 3
}

pub(crate) fn next_dye(front: usize) -> usize {
    (front + 2) % 3
}

fn field(device: &Device, label: &str, [width, height]: [u32; 2], format: TextureFormat) -> TextureView {
    device
        .create_texture(&TextureDescriptor {
            label: Some(label),
            size: Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&TextureViewDescriptor::default())
}

pub(crate) struct Bindings {
    pub(crate) velocity: BindGroup,
    pub(crate) vorticity: BindGroup,
    pub(crate) pressure: [BindGroup; 2],
    pub(crate) gradient: [BindGroup; 2],
    pub(crate) advect_velocity: BindGroup,
    pub(crate) reverse: BindGroup,
    pub(crate) backdrop: BindGroup,
    pub(crate) dye: [DyeBindings; 3],
}

pub(crate) struct DyeBindings {
    pub(crate) buoyancy: BindGroup,
    pub(crate) advection: BindGroup,
    pub(crate) correction: BindGroup,
    pub(crate) splat: BindGroup,
    pub(crate) broad: BindGroup,
    pub(crate) display: BindGroup,
}

#[cfg(all(test, feature = "private-tests"))]
#[path = "fields.tests.rs"]
mod tests;
