use smoke_settings::SimulationOptions;
use wgpu::{BindGroup, CommandEncoder, RenderPipeline, TextureView};

use crate::fields::{Fields, next_dye, previous_dye};
use crate::gpu::{Gpu, Pipelines, draw};
use crate::parameters::{FixedSlot, buoyancy_slot, splat_slot};

pub(crate) fn advance(
    fields: &mut Fields,
    encoder: &mut CommandEncoder,
    gpu: &Gpu,
    options: &SimulationOptions,
    substep: u32,
) {
    let pipes = &gpu.pipelines;
    let bindings = &fields.bindings;
    let mut commands = StepDraw {
        encoder,
        stride: gpu.stride,
    };
    commands.fixed(&fields.curl, &pipes.curl, &bindings.velocity, FixedSlot::Unused);
    commands.fixed(
        &fields.velocity[1],
        &pipes.vorticity,
        &bindings.vorticity,
        FixedSlot::Vorticity,
    );
    commands.raw(
        &fields.velocity[0],
        &pipes.buoyancy,
        &bindings.dye[fields.dye_front].buoyancy,
        buoyancy_slot(substep),
    );
    project_velocity(
        &mut commands,
        fields,
        pipes,
        options.effective_pressure_iterations(),
    );
    transport_dye(
        &mut commands,
        fields,
        pipes,
        options.transport_correction > 0.0,
        substep,
    );
}

struct StepDraw<'a> {
    encoder: &'a mut CommandEncoder,
    stride: u32,
}

impl StepDraw<'_> {
    fn fixed(
        &mut self,
        target: &TextureView,
        pipeline: &RenderPipeline,
        inputs: &BindGroup,
        slot: FixedSlot,
    ) {
        self.raw(target, pipeline, inputs, slot as u32);
    }

    fn raw(
        &mut self,
        target: &TextureView,
        pipeline: &RenderPipeline,
        inputs: &BindGroup,
        slot: u32,
    ) {
        draw(self.encoder, target, pipeline, inputs, slot * self.stride);
    }
}

fn project_velocity(
    commands: &mut StepDraw<'_>,
    fields: &mut Fields,
    pipes: &Pipelines,
    iterations: u32,
) {
    let bindings = &fields.bindings;
    commands.fixed(
        &fields.divergence,
        &pipes.divergence,
        &bindings.velocity,
        FixedSlot::Divergence,
    );
    let mut pressure = fields.pressure_front;
    commands.fixed(
        &fields.pressure[1 - pressure],
        &pipes.clear,
        &bindings.pressure[pressure],
        FixedSlot::PressureRetention,
    );
    pressure = 1 - pressure;
    for _ in 0..iterations {
        commands.fixed(
            &fields.pressure[1 - pressure],
            &pipes.pressure,
            &bindings.pressure[pressure],
            FixedSlot::PressureBoundary,
        );
        pressure = 1 - pressure;
    }
    fields.pressure_front = pressure;
    commands.fixed(
        &fields.velocity[1],
        &pipes.gradient,
        &bindings.gradient[pressure],
        FixedSlot::GradientBoundary,
    );
    commands.fixed(
        &fields.velocity[0],
        &pipes.advect_velocity,
        &bindings.advect_velocity,
        FixedSlot::AdvectVelocity,
    );
}

fn transport_dye(
    commands: &mut StepDraw<'_>,
    fields: &mut Fields,
    pipes: &Pipelines,
    corrected: bool,
    substep: u32,
) {
    let dye = &fields.bindings.dye[fields.dye_front];
    let transported = &fields.dye[previous_dye(fields.dye_front)];
    if corrected {
        commands.fixed(
            &fields.forward,
            &pipes.advect_dye,
            &dye.advection,
            FixedSlot::AdvectDye,
        );
        commands.fixed(
            &fields.reverse,
            &pipes.advect_dye,
            &fields.bindings.reverse,
            FixedSlot::ReverseDye,
        );
        commands.fixed(
            transported,
            &pipes.corrected_transport,
            &dye.correction,
            FixedSlot::CorrectDye,
        );
    } else {
        commands.fixed(
            transported,
            &pipes.advect_dye,
            &dye.advection,
            FixedSlot::AdvectDye,
        );
    }
    let newest = next_dye(fields.dye_front);
    commands.raw(&fields.dye[newest], &pipes.splat, &dye.splat, splat_slot(substep));
    fields.dye_front = newest;
}
