use std::collections::VecDeque;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::time::{Duration, Instant};

use image::ImageEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use smoke_sim::{FrameInput, GlassRects, RoomImage, Simulation};
use wgpu::{
    Backends, Buffer, BufferDescriptor, BufferUsages, CommandEncoderDescriptor, Device,
    DeviceDescriptor, DeviceType, Extent3d, Instance, InstanceDescriptor, LoadOp, LoadOpDontCare,
    Operations, PollType, PowerPreference, Queue, RenderPassColorAttachment, RenderPassDescriptor,
    RequestAdapterOptions, StoreOp, SubmissionIndex, TexelCopyBufferInfo, TexelCopyBufferLayout,
    Texture, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView,
    TextureViewDescriptor,
};

use crate::arguments::Arguments;

const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const ROOM: &[u8] = include_bytes!("../../app/assets/room.jpg");
const BATCH_STEPS: u32 = 16;
const MAX_IN_FLIGHT: usize = 4;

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
    let mut in_flight = VecDeque::with_capacity(MAX_IN_FLIGHT);

    for &frame in &arguments.frames {
        while completed + BATCH_STEPS < frame {
            let sub = submit_steps(&device, &queue, &mut simulation, &arguments, BATCH_STEPS);
            in_flight.push_back(sub);
            if in_flight.len() >= MAX_IN_FLIGHT {
                wait(&device, in_flight.pop_front())?;
            }
            completed += BATCH_STEPS;
        }
        let final_steps = frame.saturating_sub(completed);
        let path = arguments.output_for_frame(frame);
        target.capture(&device, &queue, &mut simulation, &arguments, final_steps, &path)?;
        in_flight.clear();
        completed = frame;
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

fn submit_steps(
    device: &Device,
    queue: &Queue,
    simulation: &mut Simulation,
    arguments: &Arguments,
    steps: u32,
) -> SubmissionIndex {
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
    simulation.prepare_frame(
        device,
        queue,
        &mut encoder,
        FrameInput {
            viewport: arguments.size.into(),
            settings: &arguments.settings,
            options: &arguments.options,
            source_anchor: None,
            glass: GlassRects::default(),
            steps,
            interpolation: 1.0,
            restart: false,
            paint: false,
            window_transparent: false,
        },
    );
    queue.submit([encoder.finish()])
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
    view: TextureView,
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
        let view = image.create_view(&TextureViewDescriptor::default());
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
            view,
            buffer,
            extent,
            row_bytes,
            aligned,
        }
    }

    fn capture(
        &self,
        device: &Device,
        queue: &Queue,
        simulation: &mut Simulation,
        arguments: &Arguments,
        steps: u32,
        path: &Path,
    ) -> Result<(), String> {
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        simulation.prepare_frame(
            device,
            queue,
            &mut encoder,
            FrameInput {
                viewport: arguments.size.into(),
                settings: &arguments.settings,
                options: &arguments.options,
                source_anchor: None,
                glass: GlassRects::default(),
                steps,
                interpolation: 1.0,
                restart: false,
                paint: true,
                window_transparent: false,
            },
        );
        let load = LoadOp::DontCare(unsafe { LoadOpDontCare::enabled() });
        simulation.paint(&mut encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &self.view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load,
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
        self.save(device, submission, path)
    }

    fn save(&self, device: &Device, submission: SubmissionIndex, path: &Path) -> Result<(), String> {
        let (send, receive) = std::sync::mpsc::channel();
        let slice = self.buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = send.send(result);
        });
        wait(device, Some(submission))?;
        receive
            .recv_timeout(Duration::from_secs(2))
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|error| error.to_string())?;
        let result = if self.aligned as usize == self.row_bytes {
            write_png(path, &mapped, self.extent.width, self.extent.height)
        } else {
            let mut pixels = Vec::with_capacity(self.row_bytes * self.extent.height as usize);
            for row in mapped.chunks_exact(self.aligned as usize) {
                pixels.extend_from_slice(&row[..self.row_bytes]);
            }
            write_png(path, &pixels, self.extent.width, self.extent.height)
        };
        drop(mapped);
        self.buffer.unmap();
        result
    }
}

fn write_png(path: &Path, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
    let file = File::create(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let encoder = PngEncoder::new_with_quality(
        BufWriter::new(file),
        CompressionType::Fast,
        FilterType::Adaptive,
    );
    encoder
        .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|error| format!("{}: {error}", path.display()))
}
