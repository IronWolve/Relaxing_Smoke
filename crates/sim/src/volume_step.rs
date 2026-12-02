use smoke_settings::SimulationOptions;
use wgpu::{CommandEncoder, Device, RenderPass, TextureFormat, TextureView};

use crate::gpu::{Gpu, paint};
use crate::parameters::{FixedSlot, buoyancy_slot, splat_slot};
use crate::volume_fields::{VolumeFields, VolumeSizes};
use crate::volume_gpu::{VolumeGpu, dispatch3d};

pub(crate) struct VolumeState {
    pub(crate) gpu: VolumeGpu,
    pub(crate) fields: VolumeFields,
}

impl VolumeState {
    pub(crate) fn new(
        device: &Device,
        sim_gpu: &Gpu,
        output_format: TextureFormat,
        size: [u32; 2],
        options: &SimulationOptions,
        backdrop: &TextureView,
        room: &TextureView,
    ) -> Self {
        let gpu = VolumeGpu::new(device, output_format);
        let limit = device.limits().max_texture_dimension_3d;
        let sizes = VolumeSizes::new(size, options, limit);
        let fields = VolumeFields::new(device, sim_gpu, &gpu, sizes, backdrop, room);
        Self { gpu, fields }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn ensure(
        slot: &mut Option<Self>,
        device: &Device,
        encoder: &mut CommandEncoder,
        sim_gpu: &Gpu,
        output: TextureFormat,
        size: [u32; 2],
        options: &SimulationOptions,
        backdrop: &TextureView,
        room: &TextureView,
        reset: bool,
        rebind: bool,
    ) {
        if !options.use_volumetric() {
            return;
        }
        if let Some(vol) = slot {
            vol.sync(device, encoder, sim_gpu, size, options, backdrop, room, reset, rebind);
        } else {
            *slot = Some(Self::new(device, sim_gpu, output, size, options, backdrop, room));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sync(
        &mut self,
        device: &Device,
        encoder: &mut CommandEncoder,
        sim_gpu: &Gpu,
        size: [u32; 2],
        options: &SimulationOptions,
        backdrop: &TextureView,
        room: &TextureView,
        reset: bool,
        rebind_backdrop: bool,
    ) {
        let limit = device.limits().max_texture_dimension_3d;
        let sizes = VolumeSizes::new(size, options, limit);
        if sizes != self.fields.sizes {
            self.fields = VolumeFields::new(device, sim_gpu, &self.gpu, sizes, backdrop, room);
        } else {
            if rebind_backdrop {
                self.fields
                    .rebuild_raymarch(device, sim_gpu, &self.gpu, backdrop, room);
            }
            if reset {
                self.fields.clear(encoder, sim_gpu, &self.gpu);
            }
        }
    }

    pub(crate) fn advance(
        &mut self,
        encoder: &mut CommandEncoder,
        sim_gpu: &Gpu,
        options: &SimulationOptions,
        substep: u32,
    ) {
        let pipes = &self.gpu.pipelines;
        let b = &self.fields.bindings;
        let stride = sim_gpu.stride;
        let flow_dims = self.fields.sizes.flow;
        let dye_dims = self.fields.sizes.dye;

        dispatch3d(encoder, &pipes.curl, &b.curl, FixedSlot::Zero as u32 * stride, flow_dims);
        dispatch3d(
            encoder,
            &pipes.vorticity,
            &b.vorticity,
            FixedSlot::Vorticity as u32 * stride,
            flow_dims,
        );
        dispatch3d(
            encoder,
            &pipes.buoyancy,
            &b.dye[self.fields.dye_front].buoyancy,
            buoyancy_slot(substep) * stride,
            flow_dims,
        );
        self.project_velocity(encoder, stride, options);
        self.transport_dye(encoder, stride, options.transport_correction > 0.0, substep, dye_dims);
    }

    fn project_velocity(
        &mut self,
        encoder: &mut CommandEncoder,
        stride: u32,
        options: &SimulationOptions,
    ) {
        let pipes = &self.gpu.pipelines;
        let b = &self.fields.bindings;
        let dims = self.fields.sizes.flow;
        dispatch3d(
            encoder,
            &pipes.divergence,
            &b.divergence,
            FixedSlot::Divergence as u32 * stride,
            dims,
        );
        let mut p = self.fields.pressure_front;
        dispatch3d(
            encoder,
            &pipes.scale,
            &b.scale_pressure[p],
            FixedSlot::PressureRetention as u32 * stride,
            dims,
        );
        p = 1 - p;
        let iters = options.effective_pressure_iterations().max(12);
        for _ in 0..iters {
            dispatch3d(
                encoder,
                &pipes.pressure,
                &b.pressure[p],
                FixedSlot::PressureBoundary as u32 * stride,
                dims,
            );
            p = 1 - p;
        }
        self.fields.pressure_front = p;
        dispatch3d(
            encoder,
            &pipes.gradient,
            &b.gradient[p],
            FixedSlot::GradientBoundary as u32 * stride,
            dims,
        );
        dispatch3d(
            encoder,
            &pipes.advect,
            &b.advect_velocity,
            FixedSlot::AdvectVelocity as u32 * stride,
            dims,
        );
    }

    fn transport_dye(
        &mut self,
        encoder: &mut CommandEncoder,
        stride: u32,
        corrected: bool,
        substep: u32,
        dims: [u32; 3],
    ) {
        let pipes = &self.gpu.pipelines;
        let front = self.fields.dye_front;
        let dye_b = &self.fields.bindings.dye[front];
        if corrected {
            dispatch3d(
                encoder,
                &pipes.advect,
                &dye_b.advect_forward,
                FixedSlot::AdvectDye as u32 * stride,
                dims,
            );
            dispatch3d(
                encoder,
                &pipes.advect,
                &self.fields.bindings.reverse_dye,
                FixedSlot::ReverseDye as u32 * stride,
                dims,
            );
            dispatch3d(
                encoder,
                &pipes.correct_splat,
                &dye_b.correct_splat,
                splat_slot(substep) * stride,
                dims,
            );
        } else {
            dispatch3d(
                encoder,
                &pipes.advect_splat,
                &dye_b.advect_splat,
                splat_slot(substep) * stride,
                dims,
            );
        }
        self.fields.dye_front = 1 - front;
    }

    pub(crate) fn prepare_display(&self, encoder: &mut CommandEncoder, sim_gpu: &Gpu) {
        let pipes = &self.gpu.pipelines;
        let b = &self.fields.bindings;
        let sizes = self.fields.sizes;
        let prep_offset = FixedSlot::VolPrep as u32 * sim_gpu.stride;
        let light_offset = FixedSlot::VolLight as u32 * sim_gpu.stride;

        dispatch3d(
            encoder,
            &pipes.prep_dye,
            &b.dye[self.fields.dye_front].prep_render,
            prep_offset,
            sizes.dye,
        );
        dispatch3d(encoder, &pipes.mip, &b.mip1, prep_offset, sizes.mip1);
        dispatch3d(encoder, &pipes.mip, &b.mip2, prep_offset, sizes.mip2);
        dispatch3d(encoder, &pipes.light, &b.light, light_offset, sizes.mip1);
    }

    pub(crate) fn paint(&self, pass: &mut RenderPass<'_>, sim_gpu: &Gpu) {
        paint(
            pass,
            &self.gpu.pipelines.raymarch,
            &self.fields.bindings.raymarch,
            FixedSlot::Display as u32 * sim_gpu.stride,
        );
    }
}
