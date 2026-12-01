use smoke_settings::SimulationOptions;
use wgpu::{
    BindGroup, CommandEncoder, Device, Extent3d, TextureDescriptor, TextureDimension,
    TextureUsages, TextureView, TextureViewDescriptor,
};

use crate::gpu::{FIELD_FORMAT, Gpu, draw, target_pass};
use crate::parameters::Parameters;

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
        let dye_height = if options.dye_height == 0 {
            ((f64::from(size[1]) * 0.54).round() as u32).clamp(280, 384)
        } else {
            options.dye_height.clamp(280, 640)
        };
        Self {
            flow: dimensions(options.sim_height.clamp(64, 256)),
            dye: dimensions(dye_height),
        }
    }
}

pub(crate) struct Fields {
    pub(crate) grids: GridSizes,
    pub(crate) velocity: [TextureView; 2],
    pub(crate) pressure: [TextureView; 2],
    pub(crate) dye: [TextureView; 3],
    pub(crate) curl: TextureView,
    pub(crate) divergence: TextureView,
    pub(crate) forward: TextureView,
    pub(crate) reverse: TextureView,
    pub(crate) bindings: Bindings,
    pub(crate) dye_front: usize,
    pub(crate) pressure_front: usize,
}

impl Fields {
    pub(crate) fn new(device: &Device, gpu: &Gpu, photo: &TextureView, grids: GridSizes) -> Self {
        let velocity = std::array::from_fn(|_| field(device, "velocity", grids.flow));
        let pressure = std::array::from_fn(|_| field(device, "pressure", grids.flow));
        let dye = std::array::from_fn(|_| field(device, "dye", grids.dye));
        let curl = field(device, "curl", grids.flow);
        let divergence = field(device, "divergence", grids.flow);
        let forward = field(device, "dye forward", grids.dye);
        let reverse = field(device, "dye reverse", grids.dye);
        let inputs = |views: &[&TextureView]| gpu.inputs(device, photo, views);
        let bindings = Bindings {
            velocity: inputs(&[&velocity[0]]),
            vorticity: inputs(&[&velocity[0], &curl]),
            pressure: std::array::from_fn(|i| inputs(&[&pressure[i], &divergence])),
            gradient: std::array::from_fn(|i| inputs(&[&pressure[i], &velocity[0]])),
            advect_velocity: inputs(&[&velocity[1], &velocity[1]]),
            reverse: inputs(&[&velocity[0], &forward]),
            dye: std::array::from_fn(|i| DyeBindings {
                buoyancy: inputs(&[&velocity[1], &dye[i]]),
                advection: inputs(&[&velocity[0], &dye[i]]),
                correction: inputs(&[&dye[i], &forward, &reverse, &velocity[0]]),
                splat: inputs(&[&dye[previous_dye(i)]]),
                display: inputs(&[&dye[i], &dye[previous_dye(i)], &velocity[0], photo]),
            }),
        };
        Self {
            grids,
            velocity,
            pressure,
            dye,
            curl,
            divergence,
            forward,
            reverse,
            bindings,
            dye_front: 0,
            pressure_front: 0,
        }
    }

    pub(crate) fn clear(&mut self, encoder: &mut CommandEncoder) {
        // Only the current fields are read before a pass overwrites the rest.
        self.dye_front = 0;
        self.pressure_front = 0;
        for target in [
            &self.velocity[0],
            &self.pressure[0],
            &self.dye[0],
            &self.dye[1],
        ] {
            drop(target_pass(encoder, target));
        }
    }

    pub(crate) fn resample_from(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        gpu: &Gpu,
        photo: &TextureView,
        old: &Self,
    ) {
        let velocity_scale = std::array::from_fn::<_, 2, _>(|i| {
            self.grids.flow[i] as f32 / old.grids.flow[i] as f32
        });
        let mut params = Parameters::new(gpu.stride, 2);
        params.set(0, &[[1.0; 4]]);
        params.set(1, &[[velocity_scale[0], velocity_scale[1], 1.0, 1.0]]);
        params.upload(device, encoder, gpu);
        let pairs = [
            (&old.velocity[0], &self.velocity[0], gpu.stride),
            (&old.pressure[old.pressure_front], &self.pressure[0], 0),
            (&old.dye[old.dye_front], &self.dye[0], 0),
            (&old.dye[previous_dye(old.dye_front)], &self.dye[1], 0),
        ];
        for (source, target, offset) in pairs {
            let inputs = gpu.inputs(device, photo, &[source]);
            draw(encoder, target, &gpu.pipelines.resample, &inputs, offset);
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

fn field(device: &Device, label: &str, [width, height]: [u32; 2]) -> TextureView {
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
            format: FIELD_FORMAT,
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
    pub(crate) dye: [DyeBindings; 3],
}

pub(crate) struct DyeBindings {
    pub(crate) buoyancy: BindGroup,
    pub(crate) advection: BindGroup,
    pub(crate) correction: BindGroup,
    pub(crate) splat: BindGroup,
    pub(crate) display: BindGroup,
}

#[cfg(all(test, feature = "private-tests"))]
#[path = "fields.tests.rs"]
mod tests;
