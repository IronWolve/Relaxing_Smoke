use std::time::Instant;

const STEP: f64 = 1.0 / 60.0;
const MAX_GAP: f64 = 0.12;
const MAX_STEPS: u32 = 4;

#[derive(Clone, Copy, Default)]
pub(crate) struct Advance {
    pub steps: u32,
    pub fraction: f32,
}

pub(crate) struct Pacing {
    last: Instant,
    fps_started: Instant,
    fps_frames: u32,
    fps: u32,
    accumulator: f64,
    period: Option<f64>,
    measured_period: Option<f64>,
    smoothing_error: f64,
}

impl Pacing {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            last: now,
            fps_started: now,
            fps_frames: 0,
            fps: 0,
            accumulator: 0.0,
            period: None,
            measured_period: None,
            smoothing_error: 0.0,
        }
    }

    pub(crate) fn fps(&self) -> u32 {
        self.fps
    }

    pub(crate) fn tick(&mut self, now: Instant, refresh_hz: Option<f32>, paused: bool) -> Advance {
        let raw = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        self.fps_frames += 1;
        let fps_window = now.duration_since(self.fps_started).as_secs_f64();
        if fps_window >= 1.0 {
            self.fps = (f64::from(self.fps_frames) / fps_window).round() as u32;
            self.fps_started = now;
            self.fps_frames = 0;
        }
        self.advance(if paused { 0.0 } else { raw }, refresh_hz)
    }

    fn advance(&mut self, raw: f64, refresh_hz: Option<f32>) -> Advance {
        let period = refresh_hz
            .filter(|&hz| hz.is_finite() && hz >= 20.0)
            .map(|hz| 1.0 / f64::from(hz));
        if self.period != period || raw > STEP * 2.0 {
            self.period = period;
            self.measured_period = None;
            self.smoothing_error = 0.0;
        }
        if raw <= 0.0 {
            return Advance {
                steps: 0,
                fraction: (self.accumulator / STEP).clamp(0.0, 1.0) as f32,
            };
        }
        let elapsed = raw.min(MAX_GAP);
        let duration = self.smoothed_duration(elapsed, period);
        self.accumulator += duration;
        // The tolerance avoids deferring an exact boundary on integer refresh ratios.
        let steps = (((self.accumulator + 1e-10) / STEP) as u32).min(MAX_STEPS);
        self.accumulator = (self.accumulator - f64::from(steps) * STEP).clamp(0.0, STEP);
        Advance {
            steps,
            fraction: (self.accumulator / STEP) as f32,
        }
    }

    fn smoothed_duration(&mut self, elapsed: f64, period: Option<f64>) -> f64 {
        let measured = self
            .measured_period
            .map_or(elapsed, |previous| previous * 0.65 + elapsed * 0.35);
        self.measured_period = Some(measured);
        let target = match period {
            Some(nominal) if (elapsed - nominal).abs() <= nominal * 0.08 => nominal,
            _ => measured.clamp(elapsed * 0.85, elapsed * 1.15),
        };
        // Spread the remaining clock error over later frames without a visible catch-up jump.
        let correction = (self.smoothing_error * 0.12).clamp(-target * 0.1, target * 0.1);
        let duration = (target + correction).clamp(elapsed * 0.8, MAX_GAP);
        self.smoothing_error = (self.smoothing_error + elapsed - duration).clamp(-STEP, STEP);
        duration
    }
}

#[cfg(all(test, feature = "private-tests"))]
#[path = "pacing.tests.rs"]
mod tests;
