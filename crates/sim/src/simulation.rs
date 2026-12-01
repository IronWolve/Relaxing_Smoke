use smoke_settings::{Settings, SimulationOptions, Source};
use wgpu::{
    BindGroup, CommandEncoder, Device, Queue, RenderPass, RenderPipeline, TextureFormat,
    TextureView,
};

use crate::fields::{Fields, GridSizes, next_dye, previous_dye};
use crate::gpu::{Gpu, Pipelines, draw, paint};
use crate::parameters::{MAX_BATCH_STEPS, Parameters, STEP_SLOTS, STEP_TIME, Slot, StepParameters};
use crate::room::{Room, RoomImage};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    pub logical: [u32; 2],
    pub physical: [u32; 2],
}

impl From<[u32; 2]> for Viewport {
    fn from(size: [u32; 2]) -> Self {
        Self {
            logical: size,
            physical: size,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Diagnostics {
    pub size: [u32; 2],
    pub flow: [u32; 2],
    pub dye: [u32; 2],
    pub source: [f32; 2],
    pub source_uv: [f32; 2],
    pub room_shift: f32,
    pub elapsed: f64,
    pub transport_frames: u64,
}

pub struct Simulation {
    gpu: Gpu,
    fields: Fields,
    room: Room,
    options: SimulationOptions,
    size: [u32; 2],
    output_is_srgb: bool,
    elapsed: f64,
    transport_frames: u64,
}

impl Simulation {
    pub fn new(
        device: &Device,
        queue: &Queue,
        output_format: TextureFormat,
        room: &RoomImage,
        size: [u32; 2],
        options: SimulationOptions,
    ) -> Self {
        let size = nonzero_size(size);
        let gpu = Gpu::new(device, output_format);
        let room = Room::new(device, queue, room);
        let grids = GridSizes::new(size, &options, device.limits().max_texture_dimension_2d);
        let fields = Fields::new(device, &gpu, &room.texture, grids);
        Self {
            gpu,
            fields,
            room,
            options,
            size,
            output_is_srgb: output_format.is_srgb(),
            elapsed: 0.0,
            transport_frames: 0,
        }
    }

    /// Encode fixed simulation steps and the parameters for the next paint.
    pub fn prepare(
        &mut self,
        device: &Device,
        _queue: &Queue,
        encoder: &mut CommandEncoder,
        size: impl Into<Viewport>,
        settings: &Settings,
        steps: u32,
        interpolation: f32,
        restart: bool,
    ) {
        let mut viewport = size.into();
        viewport.logical = nonzero_size(viewport.logical);
        viewport.physical = nonzero_size(viewport.physical);
        self.resize_or_restart(device, encoder, viewport.logical, restart);

        let effective = settings.effective(&self.options);
        let source = Source::for_size(viewport.logical);
        let aspect = viewport.logical[0] as f32 / viewport.logical[1] as f32;
        let inputs = StepParameters {
            settings,
            options: &self.options,
            effective: &effective,
            source: &source,
            aspect,
            dt: STEP_TIME * f64::from(effective.flow_rate),
        };
        let mut remaining = steps;
        loop {
            let count = remaining.min(MAX_BATCH_STEPS);
            let mut params = Parameters::new(self.gpu.stride, (count * STEP_SLOTS).max(1));
            for step in 0..count {
                self.elapsed += inputs.dt;
                inputs.write(&mut params, step, self.elapsed);
            }
            remaining -= count;
            if remaining == 0 {
                // Only passes without parameters use slot zero during the step.
                inputs.write_display(
                    &mut params,
                    viewport,
                    self.room.size,
                    self.output_is_srgb,
                    interpolation.clamp(0.0, 1.0),
                );
            }
            params.upload(device, encoder, &self.gpu);
            for step in 0..count {
                advance(&mut self.fields, encoder, &self.gpu, &self.options, step);
            }
            if remaining == 0 {
                break;
            }
        }
        self.transport_frames += u64::from(steps);
    }

    pub fn paint(&self, pass: &mut RenderPass<'_>) {
        let inputs = &self.fields.bindings.dye[self.fields.dye_front].display;
        paint(pass, &self.gpu.pipelines.display, inputs, 0);
    }

    pub fn diagnostics(&self) -> Diagnostics {
        let source = Source::for_size(self.size);
        Diagnostics {
            size: self.size,
            flow: self.fields.grids.flow,
            dye: self.fields.grids.dye,
            source: source.position,
            source_uv: source.uv,
            room_shift: source.room_shift,
            elapsed: self.elapsed,
            transport_frames: self.transport_frames,
        }
    }

    fn resize_or_restart(
        &mut self,
        device: &Device,
        encoder: &mut CommandEncoder,
        size: [u32; 2],
        restart: bool,
    ) {
        let resized = self.size != size;
        let reset_fields = restart || (resized && self.options.strict_original);
        let grids = GridSizes::new(
            size,
            &self.options,
            device.limits().max_texture_dimension_2d,
        );
        if grids != self.fields.grids {
            let fields = Fields::new(device, &self.gpu, &self.room.texture, grids);
            if !reset_fields {
                fields.resample_from(device, encoder, &self.gpu, &self.room.texture, &self.fields);
            }
            self.fields = fields;
        } else if reset_fields {
            self.fields.clear(encoder);
        }
        self.size = size;
        if reset_fields {
            self.transport_frames = 0;
        }
        if restart {
            self.elapsed = 0.0;
        }
    }
}

fn nonzero_size(size: [u32; 2]) -> [u32; 2] {
    size.map(|value| value.max(1))
}

fn advance(
    fields: &mut Fields,
    encoder: &mut CommandEncoder,
    gpu: &Gpu,
    options: &SimulationOptions,
    step: u32,
) {
    let pipes = &gpu.pipelines;
    let bindings = &fields.bindings;
    let mut commands = StepDraw {
        encoder,
        stride: gpu.stride,
        step,
    };
    commands.pass(&fields.curl, &pipes.curl, &bindings.velocity, Slot::Unused);
    commands.pass(
        &fields.velocity[1],
        &pipes.vorticity,
        &bindings.vorticity,
        Slot::Vorticity,
    );
    commands.pass(
        &fields.velocity[0],
        &pipes.buoyancy,
        &bindings.dye[fields.dye_front].buoyancy,
        Slot::Buoyancy,
    );
    project_velocity(
        &mut commands,
        fields,
        pipes,
        options.pressure_iterations.clamp(1, 32),
    );
    transport_dye(
        &mut commands,
        fields,
        pipes,
        options.transport_correction > 0.0,
    );
}

struct StepDraw<'a> {
    encoder: &'a mut CommandEncoder,
    stride: u32,
    step: u32,
}

impl StepDraw<'_> {
    fn pass(
        &mut self,
        target: &TextureView,
        pipeline: &RenderPipeline,
        inputs: &BindGroup,
        slot: Slot,
    ) {
        draw(
            self.encoder,
            target,
            pipeline,
            inputs,
            slot.index(self.step) * self.stride,
        );
    }
}

fn project_velocity(
    commands: &mut StepDraw<'_>,
    fields: &mut Fields,
    pipes: &Pipelines,
    iterations: u32,
) {
    let bindings = &fields.bindings;
    commands.pass(
        &fields.divergence,
        &pipes.divergence,
        &bindings.velocity,
        Slot::Divergence,
    );

    let mut pressure = fields.pressure_front;
    commands.pass(
        &fields.pressure[1 - pressure],
        &pipes.clear,
        &bindings.pressure[pressure],
        Slot::PressureRetention,
    );
    pressure = 1 - pressure;
    for _ in 0..iterations {
        commands.pass(
            &fields.pressure[1 - pressure],
            &pipes.pressure,
            &bindings.pressure[pressure],
            Slot::Unused,
        );
        pressure = 1 - pressure;
    }
    fields.pressure_front = pressure;
    commands.pass(
        &fields.velocity[1],
        &pipes.gradient,
        &bindings.gradient[pressure],
        Slot::Unused,
    );
    commands.pass(
        &fields.velocity[0],
        &pipes.advection,
        &bindings.advect_velocity,
        Slot::AdvectVelocity,
    );
}

fn transport_dye(
    commands: &mut StepDraw<'_>,
    fields: &mut Fields,
    pipes: &Pipelines,
    corrected: bool,
) {
    let dye = &fields.bindings.dye[fields.dye_front];
    let transported = &fields.dye[previous_dye(fields.dye_front)];
    if corrected {
        commands.pass(
            &fields.forward,
            &pipes.advection,
            &dye.advection,
            Slot::AdvectDye,
        );
        commands.pass(
            &fields.reverse,
            &pipes.advection,
            &fields.bindings.reverse,
            Slot::ReverseDye,
        );
        commands.pass(
            transported,
            &pipes.corrected_transport,
            &dye.correction,
            Slot::CorrectDye,
        );
    } else {
        commands.pass(
            transported,
            &pipes.advection,
            &dye.advection,
            Slot::AdvectDye,
        );
    }
    let newest = next_dye(fields.dye_front);
    commands.pass(&fields.dye[newest], &pipes.splat, &dye.splat, Slot::Splat);
    fields.dye_front = newest;
}
