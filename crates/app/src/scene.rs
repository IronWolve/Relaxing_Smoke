use std::env;
use std::str::FromStr;
use std::sync::{Arc, OnceLock};

use eframe::{CreationContext, SurfaceConfig, WgpuConfiguration, egui_wgpu, wgpu};
use egui::{PaintCallbackInfo, Rect};
use smoke_settings::{Settings, SimulationOptions};
use smoke_sim::{RoomImage, Simulation, Viewport};

use crate::pacing::Advance;

#[derive(Clone, Copy)]
pub(crate) struct Backend(wgpu::Backends);

impl FromStr for Backend {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "dx12" => Ok(Self(wgpu::Backends::DX12)),
            "vulkan" => Ok(Self(wgpu::Backends::VULKAN)),
            _ => Err("--backend expects dx12 or vulkan".to_owned()),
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
    let latency = if mode == wgpu::PresentMode::Mailbox {
        2
    } else {
        1
    };
    SurfaceConfig {
        present_mode: mode,
        desired_maximum_frame_latency: Some(latency),
    }
}

pub(crate) fn load(
    context: &CreationContext<'_>,
    options: SimulationOptions,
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
    let room = image::load_from_memory_with_format(
        include_bytes!("../assets/room.jpg"),
        image::ImageFormat::Jpeg,
    )
    .map_err(|error| format!("Could not decode the room photograph: {error}"))?
    .into_rgba8();
    let (width, height) = room.dimensions();
    let room = RoomImage {
        width,
        height,
        rgba: room.into_raw(),
    };
    let simulation = Simulation::new(
        &graphics.device,
        &graphics.queue,
        graphics.target_format,
        &room,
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

pub(crate) fn callback(
    rect: Rect,
    settings: Settings,
    advance: Advance,
    restart: bool,
) -> egui::epaint::PaintCallback {
    egui_wgpu::Callback::new_paint_callback(
        rect,
        SceneFrame {
            logical: [
                rect.width().round().max(1.0) as u32,
                rect.height().round().max(1.0) as u32,
            ],
            settings,
            advance,
            restart,
        },
    )
}

struct SceneFrame {
    logical: [u32; 2],
    settings: Settings,
    advance: Advance,
    restart: bool,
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
            let size = Viewport {
                logical: self.logical,
                physical: screen.size_in_pixels,
            };
            simulation.prepare(
                device,
                queue,
                encoder,
                size,
                &self.settings,
                self.advance.steps,
                self.advance.fraction,
                self.restart,
            );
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
