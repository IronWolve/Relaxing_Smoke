use std::path::Path;
use std::time::{Duration, Instant};

use smoke_sim::{RoomImage, Simulation};
use wgpu::{
    Backends, Buffer, BufferDescriptor, BufferUsages, Color, CommandEncoderDescriptor, Device,
    DeviceDescriptor, DeviceType, Extent3d, Instance, InstanceDescriptor, LoadOp, Operations,
    PollType, PowerPreference, Queue, RenderPassColorAttachment, RenderPassDescriptor,
    RequestAdapterOptions, StoreOp, SubmissionIndex, TexelCopyBufferInfo, TexelCopyBufferLayout,
    Texture, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
    TextureViewDescriptor,
};

use crate::arguments::Arguments;

const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const ROOM: &[u8] = include_bytes!("../../app/assets/room.jpg");

pub fn run(arguments: Arguments) -> Result<(), String> {
    let started = Instant::now();
    let (device, queue) = open_device(&arguments)?;
    let room = image::load_from_memory(ROOM)
        .map_err(|error| error.to_string())?
        .into_rgba8();
    let room = RoomImage {
        width: room.width(),
        height: room.height(),
        rgba: room.into_raw(),
    };
    let target = Target::new(&device, arguments.size);
    let mut simulation = Simulation::new(
        &device,
        &queue,
        FORMAT,
        &room,
        arguments.size,
        arguments.options,
    );
    let mut completed = 0;

    for &frame in &arguments.frames {
        while completed < frame {
            let steps = (frame - completed).min(8);
            let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
            simulation.prepare(
                &device,
                &queue,
                &mut encoder,
                arguments.size,
                &arguments.settings,
                steps,
                1.0,
                false,
            );
            let submission = queue.submit([encoder.finish()]);
            wait(&device, Some(submission))?;
            completed += steps;
        }
        let path = arguments.output_for_frame(frame);
        target.write(&device, &queue, &mut simulation, &arguments, &path)?;
        println!(
            "Frame {frame:04} ({:.3} s)  {}",
            f64::from(frame) / 60.0,
            path.display()
        );
    }
    println!(
        "Captured {} image(s) at {}×{} through {} steps in {:.2} s",
        arguments.frames.len(),
        arguments.size[0],
        arguments.size[1],
        completed,
        started.elapsed().as_secs_f64(),
    );
    Ok(())
}

fn open_device(arguments: &Arguments) -> Result<(Device, Queue), String> {
    let software = std::env::var_os("SOFTWARE_ADAPTER_ONLY").is_some();
    let mut descriptor = InstanceDescriptor::new_without_display_handle_from_env();
    if let Some(backend) = arguments.backend {
        descriptor.backends = backend;
    }
    if software && cfg!(target_os = "linux") {
        descriptor.backends = Backends::VULKAN;
    }
    let backends = descriptor.backends;
    let instance = Instance::new(descriptor);
    let adapter = if software {
        pollster::block_on(instance.enumerate_adapters(backends))
            .into_iter()
            .find(|adapter| adapter.get_info().device_type == DeviceType::Cpu)
            .ok_or("no software graphics adapter found")?
    } else {
        pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|error| error.to_string())?
    };
    let info = adapter.get_info();
    println!(
        "Adapter  {} ({:?}, {:?})",
        info.name, info.backend, info.device_type
    );
    pollster::block_on(adapter.request_device(&DeviceDescriptor::default()))
        .map_err(|error| error.to_string())
}

fn wait(device: &Device, submission_index: Option<SubmissionIndex>) -> Result<(), String> {
    device
        .poll(PollType::Wait {
            submission_index,
            timeout: Some(Duration::from_secs(30)),
        })
        .map(|_| ())
        .map_err(|error| error.to_string())
}

struct Target {
    image: Texture,
    buffer: Buffer,
    extent: Extent3d,
    row_bytes: usize,
    aligned: u32,
}

impl Target {
    fn new(device: &Device, [width, height]: [u32; 2]) -> Self {
        let extent = Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let image = device.create_texture(&TextureDescriptor {
            label: Some("capture image"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let row_bytes = width as usize * 4;
        let aligned = (row_bytes as u32).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("capture readback"),
            size: u64::from(aligned) * u64::from(height),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            image,
            buffer,
            extent,
            row_bytes,
            aligned,
        }
    }

    fn write(
        &self,
        device: &Device,
        queue: &Queue,
        simulation: &mut Simulation,
        arguments: &Arguments,
        path: &Path,
    ) -> Result<(), String> {
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        simulation.prepare(
            device,
            queue,
            &mut encoder,
            arguments.size,
            &arguments.settings,
            0,
            1.0,
            false,
        );
        let view = self.image.create_view(&TextureViewDescriptor::default());
        simulation.paint(&mut encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::TRANSPARENT),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        }));
        encoder.copy_texture_to_buffer(
            self.image.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &self.buffer,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.aligned),
                    rows_per_image: None,
                },
            },
            self.extent,
        );
        let submission = queue.submit([encoder.finish()]);
        let pixels = self.read(device, submission)?;
        image::save_buffer(
            path,
            &pixels,
            self.extent.width,
            self.extent.height,
            image::ColorType::Rgba8,
        )
        .map_err(|error| format!("{}: {error}", path.display()))
    }

    fn read(&self, device: &Device, submission: SubmissionIndex) -> Result<Vec<u8>, String> {
        let (send, receive) = std::sync::mpsc::channel();
        let slice = self.buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = send.send(result);
        });
        wait(device, Some(submission))?;
        receive
            .recv_timeout(Duration::from_secs(1))
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|error| error.to_string())?;
        let mut pixels = Vec::with_capacity(self.row_bytes * self.extent.height as usize);
        for row in mapped.chunks_exact(self.aligned as usize) {
            pixels.extend_from_slice(&row[..self.row_bytes]);
        }
        drop(mapped);
        self.buffer.unmap();
        Ok(pixels)
    }
}
