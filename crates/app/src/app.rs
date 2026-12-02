use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use eframe::{App, CreationContext, Frame, wgpu::PresentMode};
use egui::{Context, CursorIcon, Id, Rect, Ui, ViewportCommand};
use smoke_settings::{Settings, SimulationOptions};
use smoke_sim::{Diagnostics, GlassRects, RoomImage};

use crate::controls::{self, PanelState};
use crate::input::{Keys, SceneInput, dropped_room, glass_rects, scene_pointer, user_active};
use crate::launch::Launch;
use crate::pacing::{Advance, Pacing};
use crate::profile::{Profile, Store, adapt_preset_on_mode_switch};
use crate::scene::SceneSubmission;
use crate::{scene, theme, toolbar};

const IDLE: Duration = Duration::from_millis(1800);
const FULLSCREEN_GUARD: Duration = Duration::from_millis(500);

pub(crate) struct Incense {
    settings: Settings,
    options: SimulationOptions,
    default_volumetric: bool,
    profile: Profile,
    store: Option<Store>,
    pacing: Pacing,
    diagnostics: Arc<Mutex<Option<Diagnostics>>>,
    pending_room: Option<Arc<RoomImage>>,
    custom_room: bool,
    source_anchor: Option<[f32; 2]>,
    last_activity: Instant,
    fullscreen_guard: Option<Instant>,
    first_fullscreen: Option<Option<usize>>,
    fullscreen: bool,
    paused: bool,
    panel_open: bool,
    show_diagnostics: bool,
    vsync: bool,
    uncapped_mode: Option<PresentMode>,
    fixed_step: bool,
    pending_steps: u32,
    advance: Advance,
    restart: bool,
    hold_capture: bool,
    room_upscaled: bool,
    last_viewport: (Option<Rect>, Option<Rect>, Option<bool>),
}

impl Incense {
    pub(crate) fn new(
        context: &CreationContext<'_>,
        mut launch: Launch,
        profile: Profile,
        store: Option<Store>,
        uncapped_mode: &OnceLock<PresentMode>,
    ) -> Result<Self, String> {
        theme::configure(&context.egui_ctx);
        let custom_room = launch.custom_room.take();
        let has_custom_room = custom_room.is_some();
        scene::load(context, launch.simulation, custom_room.as_ref())?;
        let monitor = profile.placement.restore(context);
        let start_fullscreen = launch.fullscreen.unwrap_or(profile.fullscreen);
        let now = Instant::now();
        let uncapped_mode = uncapped_mode.get().copied();
        let vsync = uncapped_mode.is_none() || launch.vsync.unwrap_or(profile.vsync);
        let mut settings = launch.settings;
        settings.normalize();
        Ok(Self {
            settings,
            options: launch.simulation,
            default_volumetric: launch.default_volumetric,
            profile,
            store,
            pacing: Pacing::new(now),
            diagnostics: Arc::new(Mutex::new(None)),
            pending_room: None,
            custom_room: has_custom_room,
            source_anchor: launch.source_anchor,
            last_activity: now,
            fullscreen_guard: start_fullscreen.then_some(now),
            first_fullscreen: start_fullscreen.then_some(monitor),
            fullscreen: false,
            paused: launch.paused,
            panel_open: false,
            show_diagnostics: false,
            vsync,
            uncapped_mode,
            fixed_step: launch.fixed_step,
            pending_steps: launch.advance_steps,
            advance: Advance::default(),
            restart: false,
            hold_capture: false,
            room_upscaled: false,
            last_viewport: (None, None, None),
        })
    }

    fn update_fullscreen(&mut self, context: &Context, active: bool, now: Instant) {
        if let Some(target) = self.first_fullscreen.take() {
            self.fullscreen = true;
            self.last_activity = now;
            self.fullscreen_guard = Some(now);
            context.send_viewport_cmd(match target {
                Some(monitor) => ViewportCommand::SetMonitor(monitor),
                None => ViewportCommand::Fullscreen(true),
            });
        } else if self.fullscreen_guard.is_none_or(|started| {
            now.duration_since(started) >= FULLSCREEN_GUARD || active == self.fullscreen
        }) {
            if active == self.fullscreen {
                self.fullscreen_guard = None;
            }
            if self.fullscreen != active {
                self.fullscreen = active;
                self.last_activity = now;
            }
        }
    }

    fn toggle_fullscreen(&mut self, context: &Context, now: Instant) {
        let next = !self.fullscreen;
        self.fullscreen = next;
        self.profile.fullscreen = next;
        self.last_activity = now;
        self.fullscreen_guard = Some(now);
        context.send_viewport_cmd(ViewportCommand::Fullscreen(next));
    }

    fn opacity(&mut self, context: &Context, now: Instant) -> f32 {
        if user_active(context) {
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
    ) -> (bool, GlassRects) {
        let keys = Keys::read(context);
        let mut restart = keys.restart;
        let blurred = self.options.backdrop_blur && !self.options.strict_original;
        let mut bar_rect = Rect::NOTHING;
        if opacity > 0.0 {
            let out = toolbar::show(
                context,
                rect,
                opacity,
                blurred,
                self.paused,
                self.panel_open,
                self.fullscreen,
            );
            bar_rect = out.rect;
            if out.action.pause {
                self.paused = !self.paused;
            }
            restart |= out.action.restart;
            if out.action.controls {
                self.panel_open = !self.panel_open;
            }
            if out.action.fullscreen {
                self.toggle_fullscreen(context, now);
                return (restart, glass_rects(context, opacity, bar_rect, Rect::NOTHING));
            }
        }
        let (editing, panel_rect) = self.show_panel(context, rect, opacity);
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
        (restart, glass_rects(context, opacity, bar_rect, panel_rect))
    }

    fn show_panel(&mut self, context: &Context, rect: Rect, opacity: f32) -> (bool, Rect) {
        if !self.panel_open || opacity <= 0.0 {
            return (false, Rect::NOTHING);
        }
        let before = self.settings;
        let diag = self.diagnostics.try_lock().ok().and_then(|slot| *slot);
        let present = self.present_label();
        let out = controls::panel(
            context,
            rect,
            opacity,
            PanelState {
                pacing: &self.pacing,
                diagnostics: diag,
                present_label: present,
                show_diagnostics: &mut self.show_diagnostics,
                settings: &mut self.settings,
                options: &mut self.options,
                vsync: &mut self.vsync,
                can_disable_vsync: self.uncapped_mode.is_some(),
                custom_source: self.source_anchor.is_some(),
                custom_room: self.custom_room,
            },
        );
        let editing = out.action.editing;
        self.apply_panel_action(context, before, out.action);
        (editing, out.rect)
    }

    fn apply_panel_action(&mut self, context: &Context, before: Settings, action: controls::PanelAction) {
        if action.reset {
            self.profile.reset_defaults(
                self.default_volumetric, &mut self.settings, &mut self.options, &mut self.vsync,
            );
            self.source_anchor = None;
            if self.custom_room {
                self.restore_default_room();
            }
            self.sync_title(context);
        } else {
            if action.mode_changed {
                adapt_preset_on_mode_switch(&mut self.settings, self.options.volumetric);
                self.sync_title(context);
            }
            self.profile.record_controls(before, self.settings);
        }
        if action.options_changed {
            self.profile.volumetric = self.options.volumetric;
            self.profile.enhanced = self.options.enhanced;
            self.profile.quality = self.options.quality;
        }
        if action.vsync_changed {
            self.profile.vsync = self.vsync;
        }
        if action.reset_source {
            self.source_anchor = None;
        }
        if action.reset_room {
            self.restore_default_room();
        }
        if action.close {
            self.panel_open = false;
        }
    }

    fn restore_default_room(&mut self) {
        if let Ok(room) = scene::default_room() {
            self.pending_room = Some(Arc::new(room));
            self.custom_room = false;
        }
    }

    fn sync_title(&self, context: &Context) {
        let title = if self.options.use_volumetric() { "Incense 3D" } else { "Incense" };
        context.send_viewport_cmd(ViewportCommand::Title(title.to_owned()));
    }

    fn present_label(&self) -> &'static str {
        match (!self.vsync).then_some(self.uncapped_mode).flatten() {
            Some(PresentMode::Mailbox) => "Mailbox",
            Some(PresentMode::Immediate) => "Immediate",
            _ => "Vsync",
        }
    }

    fn pace(&mut self, now: Instant, monitor_hz: Option<f32>, restart: bool) -> Advance {
        if restart {
            self.pacing = Pacing::new(now);
        }
        if self.hold_capture && (!self.paused || restart) {
            self.hold_capture = false;
            if !restart {
                self.pacing.sync_to_latest();
            }
        }
        let mut advance =
            self.pacing.tick(now, monitor_hz, self.vsync, self.paused || self.pending_steps > 0);
        if self.pending_steps > 0 {
            advance.steps = self.pending_steps.min(8);
            self.pending_steps -= advance.steps;
            self.hold_capture = self.pending_steps == 0;
            self.paused = self.hold_capture;
            advance.fraction = 1.0;
        } else if self.hold_capture || self.fixed_step || self.options.strict_original {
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
            println!("Room photo  1280×720, scaled to cover {:.0}×{:.0}", size.x, size.y);
        }
        self.room_upscaled = upscaled;
    }

    fn schedule_repaint(&self, context: &Context, opacity: f32, now: Instant) {
        let animating = opacity > 0.0 && opacity < 1.0;
        let visible_panel = self.panel_open && opacity > 0.0;
        if !self.paused || self.pending_steps > 0 || self.restart || visible_panel || animating {
            context.request_repaint();
        } else if self.fullscreen && opacity > 0.0 {
            let remaining = IDLE.saturating_sub(now.duration_since(self.last_activity));
            context.request_repaint_after(remaining.max(Duration::from_millis(16)));
        }
    }
}

impl App for Incense {
    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        let context = ui.ctx().clone();
        let rect = context.viewport_rect();
        let now = Instant::now();
        if let Some(room) = dropped_room(&context) {
            self.pending_room = Some(room);
            self.custom_room = true;
            self.last_activity = now;
        }
        let double_clicked = match scene_pointer(ui, rect) {
            SceneInput::ToggleFullscreen => true,
            SceneInput::Anchor(anchor) => {
                self.source_anchor = anchor;
                false
            }
            SceneInput::None => false,
        };
        let (active, refresh, vp_sig) = context.input(|input| {
            let vp = input.viewport();
            (
                vp.fullscreen.unwrap_or(self.fullscreen),
                vp.monitor_refresh_rate,
                (vp.outer_rect, vp.inner_rect, vp.maximized),
            )
        });
        self.update_fullscreen(&context, active, now);
        let opacity = self.opacity(&context, now);
        let (restart, glass) = self.show_controls(&context, rect, opacity, now, double_clicked);
        self.restart = restart;
        if opacity < 1.0 && self.fullscreen {
            context.set_cursor_icon(CursorIcon::None);
        }
        self.advance = self.pace(now, refresh, self.restart);
        self.update_presentation(frame);
        self.report_room_scale(rect.size() * context.pixels_per_point());
        if !self.fullscreen && !active && self.fullscreen_guard.is_none() && self.last_viewport != vp_sig {
            self.last_viewport = vp_sig;
            self.profile.placement.observe(frame);
        }
        if let Some(store) = &mut self.store {
            store.update(&self.profile, now);
        }
        ui.painter().add(scene::callback(SceneSubmission {
            rect,
            settings: self.settings,
            options: self.options,
            source_anchor: self.source_anchor,
            glass,
            advance: self.advance,
            restart: self.restart,
            new_room: self.pending_room.take(),
            diagnostics: Arc::clone(&self.diagnostics),
        }));
        self.schedule_repaint(&context, opacity, now);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.options.transparent_background {
            [0.0; 4]
        } else {
            theme::BACKGROUND.to_normalized_gamma_f32()
        }
    }
}
