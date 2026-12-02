use std::env;
use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, Mutex, OnceLock};

use eframe::{CreationContext, SurfaceConfig, WgpuConfiguration, egui_wgpu, wgpu};
use egui::{PaintCallbackInfo, Rect};
use smoke_settings::{Settings, SimulationOptions};
use smoke_sim::{Diagnostics, FrameInput, GlassRects, RoomImage, Simulation, Viewport};

use crate::pacing::Advance;

const EMBEDDED_ROOM: &[u8] = include_bytes!("../assets/room.jpg");

#[derive(Clone, Copy)]
pub(crate) struct Backend(wgpu::Backends);

impl FromStr for Backend {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "dx12" => Ok(Self(wgpu::Backends::DX12)),
            "vulkan" => Ok(Self(wgpu::Backends::VULKAN)),
            "metal" => Ok(Self(wgpu::Backends::METAL)),
            _ => Err("--backend expects dx12, vulkan, or metal".to_owned()),
        }
    }
}

pub(crate) fn create_graphics(
    backend: Option<Backend>,
) -> Result<(WgpuConfiguration, Arc<OnceLock<wgpu::PresentMode>>), String> {
    let software_only = env::var_os("SOFTWARE_ADAPTER_ONLY").is_some();
    if software_only && backend.is_some_and(|backend| backend.0 != wgpu::Backends::VULKAN) {
        return Err("Software rendering requires the Vulkan adapter".to_owned());
    }
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    if software_only {
        setup.instance_descriptor.backends = wgpu::Backends::VULKAN;
    } else if let Some(backend) = backend {
        setup.instance_descriptor.backends = backend.0;
    }
    let uncapped = Arc::new(OnceLock::new());
    let selected_mode = Arc::clone(&uncapped);
    setup.native_adapter_selector = Some(Arc::new(move |adapters, surface| {
        let adapter = adapters
            .iter()
            .filter(|adapter| {
                !software_only || adapter.get_info().device_type == wgpu::DeviceType::Cpu
            })
            .filter(|adapter| surface.is_none_or(|surface| adapter.is_surface_supported(surface)))
            .min_by_key(|adapter| match adapter.get_info().device_type {
                wgpu::DeviceType::DiscreteGpu => 0,
                wgpu::DeviceType::IntegratedGpu => 1,
                wgpu::DeviceType::VirtualGpu => 2,
                wgpu::DeviceType::Other => 3,
                wgpu::DeviceType::Cpu => 4,
            })
            .ok_or_else(|| {
                if software_only {
                    "No software adapter is available"
                } else {
                    "No compatible graphics adapter is available"
                }
                .to_owned()
            })?;
        if let Some(surface) = surface {
            let caps = surface.get_capabilities(adapter);
            let mode = [wgpu::PresentMode::Mailbox, wgpu::PresentMode::Immediate]
                .into_iter()
                .find(|mode| caps.present_modes.contains(mode));
            if let Some(mode) = mode {
                let _ = selected_mode.set(mode);
            }
        }
        Ok(adapter.clone())
    }));
    let config = WgpuConfiguration {
        surface: presentation(wgpu::PresentMode::Fifo),
        wgpu_setup: setup.into(),
        ..Default::default()
    };
    Ok((config, uncapped))
}

pub(crate) fn presentation(mode: wgpu::PresentMode) -> SurfaceConfig {
    let latency = if mode == wgpu::PresentMode::Immediate {
        1
    } else {
        2
    };
    SurfaceConfig {
        present_mode: mode,
        desired_maximum_frame_latency: Some(latency),
    }
}

pub(crate) fn default_room() -> Result<RoomImage, String> {
    let room = image::load_from_memory_with_format(EMBEDDED_ROOM, image::ImageFormat::Jpeg)
        .map_err(|error| format!("Could not decode the room photograph: {error}"))?
        .into_rgba8();
    let (width, height) = room.dimensions();
    Ok(RoomImage {
        width,
        height,
        rgba: room.into_raw(),
    })
}

pub(crate) fn decode_room_bytes(bytes: &[u8]) -> Result<RoomImage, String> {
    let room = image::load_from_memory(bytes)
        .map_err(|error| format!("Could not decode image: {error}"))?
        .into_rgba8();
    let (width, height) = room.dimensions();
    if width == 0 || height == 0 {
        return Err("Image has zero dimensions".to_owned());
    }
    Ok(RoomImage {
        width,
        height,
        rgba: room.into_raw(),
    })
}

pub(crate) fn decode_room_file(path: &Path) -> Result<RoomImage, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    decode_room_bytes(&bytes)
}

pub(crate) fn load(
    context: &CreationContext<'_>,
    options: SimulationOptions,
    custom_room: Option<&RoomImage>,
) -> Result<(), String> {
    let graphics = context
        .wgpu_render_state
        .as_ref()
        .ok_or("The renderer is unavailable")?;
    let adapter = graphics.adapter.get_info();
    println!(
        "Graphics  {} ({:?}, {:?})",
        adapter.name, adapter.backend, adapter.device_type
    );
    let fallback;
    let room = match custom_room {
        Some(room) => room,
        None => {
            fallback = default_room()?;
            &fallback
        }
    };
    let simulation = Simulation::new(
        &graphics.device,
        &graphics.queue,
        graphics.target_format,
        room,
        [1280, 720],
        options,
    );
    graphics
        .renderer
        .write()
        .callback_resources
        .insert(simulation);
    Ok(())
}

pub(crate) struct SceneSubmission {
    pub rect: Rect,
    pub settings: Settings,
    pub options: SimulationOptions,
    pub source_anchor: Option<[f32; 2]>,
    pub glass: GlassRects,
    pub advance: Advance,
    pub restart: bool,
    pub new_room: Option<Arc<RoomImage>>,
    pub diagnostics: Arc<Mutex< Option<Diagnostics> >>,
}

pub(crate) fn callback(sub: SceneSubmission) -> egui::epaint::PaintCallback {
    let logical = [
        sub.rect.width().round().max(1.0) as u32,
        sub.rect.height().round().max(1.0) as u32,
    ];
    egui_wgpu::Callback::new_paint_callback(
        sub.rect,
        SceneFrame {
            logical,
            sub,
        },
    )
}

struct SceneFrame {
    logical: [u32; 2],
    sub: SceneSubmission,
}

impl egui_wgpu::CallbackTrait for SceneFrame {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(simulation) = resources.get_mut::<Simulation>() {
            if let Some(room) = &self.sub.new_room {
                simulation.set_room(device, queue, room);
            }
            let viewport = Viewport {
                logical: self.logical,
                physical: screen.size_in_pixels,
            };
            simulation.prepare_frame(
                device,
                queue,
                encoder,
                FrameInput {
                    viewport,
                    settings: &self.sub.settings,
                    options: &self.sub.options,
                    source_anchor: self.sub.source_anchor,
                    glass: self.sub.glass,
                    steps: self.sub.advance.steps,
                    interpolation: self.sub.advance.fraction,
                    restart: self.sub.restart,
                    paint: true,
                    window_transparent: self.sub.options.transparent_background,
                },
            );
            if let Ok(mut slot) = self.sub.diagnostics.try_lock() {
                *slot = Some(simulation.diagnostics());
            }
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(simulation) = resources.get::<Simulation>() {
            simulation.paint(pass);
        }
    }
}
