use std::time::Instant;

const STEP: f64 = 1.0 / 60.0;
const MAX_GAP: f64 = 0.12;
const MAX_STEPS: u32 = 4;
pub(crate) const HISTORY_LEN: usize = 120;

const STANDARD_RATES: [f64; 11] = [
    59.94, 60.0, 75.0, 90.0, 100.0, 120.0, 144.0, 165.0, 180.0, 240.0, 360.0,
];

#[derive(Clone, Copy, Default)]
pub(crate) struct Advance {
    pub steps: u32,
    pub fraction: f32,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct FrameSample {
    pub raw_ms: f32,
    pub shown_ms: f32,
}

pub(crate) struct Pacing {
    last: Instant,
    fps_started: Instant,
    fps_frames: u32,
    step_count: u32,
    fps: Option<u32>,
    steps_per_sec: u32,
    accumulator: f64,
    period: Option<f64>,
    measured_period: Option<f64>,
    stable_frames: u32,
    smoothing_error: f64,
    history: [FrameSample; HISTORY_LEN],
    head: usize,
    samples: usize,
}

impl Pacing {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            last: now,
            fps_started: now,
            fps_frames: 0,
            step_count: 0,
            fps: None,
            steps_per_sec: 0,
            accumulator: 0.0,
            period: None,
            measured_period: None,
            stable_frames: 0,
            smoothing_error: 0.0,
            history: [FrameSample::default(); HISTORY_LEN],
            head: 0,
            samples: 0,
        }
    }

    pub(crate) fn fps(&self) -> Option<u32> {
        self.fps
    }

    pub(crate) fn steps_per_second(&self) -> u32 {
        self.steps_per_sec
    }

    pub(crate) fn sync_to_latest(&mut self) {
        self.accumulator = STEP - 1e-9;
    }

    pub(crate) fn samples(&self) -> impl Iterator<Item = FrameSample> + '_ {
        let start = if self.samples < HISTORY_LEN {
            0
        } else {
            self.head
        };
        (0..self.samples).map(move |i| self.history[(start + i) % HISTORY_LEN])
    }

    pub(crate) fn tick(
        &mut self,
        now: Instant,
        refresh_hz: Option<f32>,
        vsync: bool,
        paused: bool,
    ) -> Advance {
        let raw = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        self.fps_frames += 1;
        let advance = self.advance_with_mode(if paused { 0.0 } else { raw }, refresh_hz, vsync);
        self.step_count += advance.steps;
        let fps_window = now.duration_since(self.fps_started).as_secs_f64();
        if fps_window >= 1.0 {
            self.fps = Some((f64::from(self.fps_frames) / fps_window).round() as u32);
            self.steps_per_sec = (f64::from(self.step_count) / fps_window).round() as u32;
            self.fps_started = now;
            self.fps_frames = 0;
            self.step_count = 0;
        }
        advance
    }

    #[cfg(all(test, feature = "private-tests"))]
    fn advance(&mut self, raw: f64, refresh_hz: Option<f32>) -> Advance {
        self.advance_with_mode(raw, refresh_hz, refresh_hz.is_some())
    }

    fn advance_with_mode(
        &mut self,
        raw: f64,
        refresh_hz: Option<f32>,
        vsync: bool,
    ) -> Advance {
        let period = refresh_hz
            .filter(|&hz| vsync && hz.is_finite() && hz >= 20.0)
            .map(|hz| 1.0 / f64::from(hz));
        if self.period != period || raw > MAX_GAP {
            self.period = period;
            self.measured_period = None;
            self.stable_frames = 0;
            self.smoothing_error = 0.0;
        }
        if raw <= 0.0 {
            return Advance {
                steps: 0,
                fraction: (self.accumulator / STEP).clamp(0.0, 1.0) as f32,
            };
        }
        let elapsed = raw.min(MAX_GAP);
        let duration = self.smoothed_duration(elapsed, period, vsync);
        self.accumulator += duration;
        // The tolerance avoids deferring an exact boundary on integer refresh ratios.
        let steps = (((self.accumulator + 1e-10) / STEP) as u32).min(MAX_STEPS);
        self.accumulator = (self.accumulator - f64::from(steps) * STEP).clamp(0.0, STEP);
        self.push_sample(raw, duration);
        Advance {
            steps,
            fraction: (self.accumulator / STEP) as f32,
        }
    }

    fn smoothed_duration(&mut self, elapsed: f64, period: Option<f64>, vsync: bool) -> f64 {
        let measured = self
            .measured_period
            .map_or(elapsed, |previous| previous * 0.65 + elapsed * 0.35);
        self.measured_period = Some(measured);
        if vsync {
            if let Some(nominal) = period.or_else(|| self.self_locked_period(elapsed, measured))
                && (elapsed - nominal).abs() <= nominal * 0.25
            {
                self.smoothing_error = 0.0;
                return nominal;
            }
        }
        let target = measured.clamp(elapsed * 0.85, elapsed * 1.15);
        let correction = (self.smoothing_error * 0.12).clamp(-target * 0.1, target * 0.1);
        let duration = (target + correction).clamp(elapsed * 0.8, MAX_GAP);
        self.smoothing_error = (self.smoothing_error + elapsed - duration).clamp(-STEP, STEP);
        duration
    }

    fn self_locked_period(&mut self, elapsed: f64, measured: f64) -> Option<f64> {
        if (elapsed - measured).abs() <= measured * 0.08 {
            self.stable_frames = self.stable_frames.saturating_add(1);
        } else {
            self.stable_frames = 0;
        }
        if self.stable_frames < 8 {
            return None;
        }
        let hz = 1.0 / measured;
        STANDARD_RATES
            .into_iter()
            .find(|&rate| (hz - rate).abs() <= rate * 0.015)
            .map_or(Some(measured), |rate| Some(1.0 / rate))
    }

    fn push_sample(&mut self, raw: f64, shown: f64) {
        self.history[self.head] = FrameSample {
            raw_ms: (raw * 1000.0) as f32,
            shown_ms: (shown * 1000.0) as f32,
        };
        self.head = (self.head + 1) % HISTORY_LEN;
        self.samples = (self.samples + 1).min(HISTORY_LEN);
    }
}

#[cfg(all(test, feature = "private-tests"))]
#[path = "pacing.tests.rs"]
mod tests;
