use std::sync::OnceLock;
use std::time::{Duration, Instant};

use eframe::{App, CreationContext, Frame, wgpu::PresentMode};
use egui::{Context, CursorIcon, Event, Id, Key, Rect, Sense, Ui, ViewportCommand};
use smoke_settings::Settings;

use crate::controls;
use crate::launch::Launch;
use crate::pacing::{Advance, Pacing};
use crate::profile::{Profile, Store};
use crate::{scene, theme};

const IDLE: Duration = Duration::from_millis(1800);

pub(crate) struct Incense {
    settings: Settings,
    profile: Profile,
    store: Option<Store>,
    pacing: Pacing,
    last_activity: Instant,
    first_fullscreen: Option<Option<usize>>,
    fullscreen: bool,
    paused: bool,
    panel_open: bool,
    vsync: bool,
    uncapped_mode: Option<PresentMode>,
    strict_original: bool,
    fixed_step: bool,
    pending_steps: u32,
    advance: Advance,
    restart: bool,
    hold_capture: bool,
    room_upscaled: bool,
}

impl Incense {
    pub(crate) fn new(
        context: &CreationContext<'_>,
        launch: Launch,
        profile: Profile,
        store: Option<Store>,
        uncapped_mode: &OnceLock<PresentMode>,
    ) -> Result<Self, String> {
        theme::configure(&context.egui_ctx);
        scene::load(context, launch.simulation)?;
        let monitor = profile.placement.restore(context);
        let start_fullscreen = launch.fullscreen.unwrap_or(profile.fullscreen);
        let now = Instant::now();
        let uncapped_mode = uncapped_mode.get().copied();
        let vsync = uncapped_mode.is_none() || launch.vsync.unwrap_or(profile.vsync);
        let mut settings = launch.settings;
        controls::normalize(&mut settings);
        Ok(Self {
            settings,
            profile,
            store,
            pacing: Pacing::new(now),
            last_activity: now,
            first_fullscreen: start_fullscreen.then_some(monitor),
            fullscreen: false,
            paused: launch.paused,
            panel_open: false,
            vsync,
            uncapped_mode,
            strict_original: launch.simulation.strict_original,
            fixed_step: launch.fixed_step,
            pending_steps: launch.advance_steps,
            advance: Advance::default(),
            restart: false,
            hold_capture: false,
            room_upscaled: false,
        })
    }

    fn update_fullscreen(&mut self, context: &Context, active: bool, now: Instant) {
        if let Some(target) = self.first_fullscreen.take() {
            self.fullscreen = true;
            self.last_activity = now;
            context.send_viewport_cmd(match target {
                Some(monitor) => ViewportCommand::SetMonitor(monitor),
                None => ViewportCommand::Fullscreen(true),
            });
        } else if self.fullscreen != active {
            self.fullscreen = active;
            self.last_activity = now;
        }
    }

    fn toggle_fullscreen(&mut self, context: &Context, now: Instant) {
        let next = !self.fullscreen;
        self.profile.fullscreen = next;
        self.last_activity = now;
        context.send_viewport_cmd(ViewportCommand::Fullscreen(next));
    }

    fn opacity(&mut self, context: &Context, now: Instant) -> f32 {
        let active = context.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    event,
                    Event::PointerMoved(_)
                        | Event::PointerButton { .. }
                        | Event::Key { pressed: true, .. }
                        | Event::MouseWheel { .. }
                )
            })
        });
        if active {
            self.last_activity = now;
        }
        let visible = !self.fullscreen || now.duration_since(self.last_activity) < IDLE;
        context.animate_bool_with_time_and_easing(
            Id::unique("controls-visibility"),
            visible,
            0.18,
            egui::emath::easing::cubic_out,
        )
    }

    fn show_controls(
        &mut self,
        context: &Context,
        rect: Rect,
        opacity: f32,
        now: Instant,
        double_click: bool,
    ) -> bool {
        let keys = Keys::read(context);
        let mut restart = keys.restart;
        if opacity > 0.0 {
            let action = controls::toolbar(
                context,
                rect,
                opacity,
                self.paused,
                self.panel_open,
                self.fullscreen,
            );
            if action.pause {
                self.paused = !self.paused;
            }
            restart |= action.restart;
            if action.controls {
                self.panel_open = !self.panel_open;
            }
            if action.fullscreen {
                self.toggle_fullscreen(context, now);
                return restart;
            }
        }
        let editing = self.show_panel(context, rect, opacity);
        if keys.pause && !editing && context.memory(|memory| memory.focused().is_none()) {
            self.paused = !self.paused;
        }
        if keys.close && self.panel_open {
            self.panel_open = false;
        } else if keys.fullscreen || double_click || (keys.close && self.fullscreen) {
            self.toggle_fullscreen(context, now);
        }
        if editing && keys.restart {
            restart = false;
        }
        restart
    }

    fn show_panel(&mut self, context: &Context, rect: Rect, opacity: f32) -> bool {
        if !self.panel_open || opacity <= 0.0 {
            return false;
        }
        let before = self.settings;
        let action = controls::panel(
            context,
            rect,
            opacity,
            self.pacing.fps(),
            &mut self.settings,
            &mut self.vsync,
            self.uncapped_mode.is_some(),
        );
        if action.reset {
            self.settings = Settings::default();
            self.profile.settings = self.settings;
            self.vsync = true;
            self.profile.vsync = true;
        } else {
            self.profile.record_controls(before, self.settings);
        }
        if action.vsync_changed {
            self.profile.vsync = self.vsync;
        }
        if action.close {
            self.panel_open = false;
        }
        action.editing
    }

    fn pace(&mut self, now: Instant, monitor_hz: Option<f32>, restart: bool) -> Advance {
        if restart {
            self.pacing = Pacing::new(now);
        }
        if self.hold_capture && (!self.paused || restart) {
            self.hold_capture = false;
        }
        let refresh = if self.vsync { monitor_hz } else { None };
        let mut advance = self
            .pacing
            .tick(now, refresh, self.paused || self.pending_steps > 0);
        if self.pending_steps > 0 {
            advance.steps = self.pending_steps.min(8);
            self.pending_steps -= advance.steps;
            self.hold_capture = self.pending_steps == 0;
            self.paused = self.hold_capture;
            advance.fraction = 1.0;
        } else if self.hold_capture || self.fixed_step || self.strict_original {
            if self.fixed_step {
                advance.steps = u32::from(!self.paused && !restart);
            }
            advance.fraction = 1.0;
        }
        advance
    }

    fn update_presentation(&self, frame: &mut Frame) {
        let mode = if self.vsync {
            PresentMode::Fifo
        } else {
            self.uncapped_mode.unwrap_or(PresentMode::Fifo)
        };
        let config = scene::presentation(mode);
        if frame.wgpu_surface_config() != Some(config) {
            frame.set_wgpu_surface_config(config);
        }
    }

    fn report_room_scale(&mut self, size: egui::Vec2) {
        let upscaled = size.x.round() > 1280.0 || size.y.round() > 720.0;
        if upscaled && !self.room_upscaled {
            println!(
                "Room photo  1280×720, scaled to cover {:.0}×{:.0}",
                size.x, size.y
            );
        }
        self.room_upscaled = upscaled;
    }
}

impl App for Incense {
    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        let context = ui.ctx().clone();
        let rect = context.viewport_rect();
        let clicked = ui
            .interact(rect, Id::unique("scene"), Sense::CLICK)
            .double_clicked();
        let now = Instant::now();
        let (active, refresh) = context.input(|input| {
            let viewport = input.viewport();
            (
                viewport.fullscreen.unwrap_or(self.fullscreen),
                viewport.monitor_refresh_rate,
            )
        });
        self.update_fullscreen(&context, active, now);
        let opacity = self.opacity(&context, now);
        self.restart = self.show_controls(&context, rect, opacity, now, clicked);
        if opacity < 1.0 && self.fullscreen {
            context.set_cursor_icon(CursorIcon::None);
        }
        self.advance = self.pace(now, refresh, self.restart);
        self.update_presentation(frame);
        self.report_room_scale(rect.size() * context.pixels_per_point());
        if !self.fullscreen && !active {
            self.profile.placement.observe(frame);
        }
        if let Some(store) = &mut self.store {
            store.update(&self.profile, now);
        }
        ui.painter().add(scene::callback(
            rect,
            self.settings,
            self.advance,
            self.restart,
        ));
        context.request_repaint();
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::BACKGROUND.to_normalized_gamma_f32()
    }
}

#[derive(Default)]
struct Keys {
    pause: bool,
    restart: bool,
    close: bool,
    fullscreen: bool,
}

impl Keys {
    fn read(context: &Context) -> Self {
        let mut keys = Self::default();
        context.input(|input| {
            for event in &input.events {
                if let Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                {
                    match key {
                        Key::Space => keys.pause = true,
                        Key::R => keys.restart = true,
                        Key::Escape => keys.close = true,
                        Key::F11 => keys.fullscreen = true,
                        Key::Enter if modifiers.alt => keys.fullscreen = true,
                        _ => (),
                    }
                }
            }
        });
        keys
    }
}
