use std::fmt::Write as _;

use eframe::{CreationContext, Frame};

#[derive(Clone, PartialEq)]
pub(crate) struct Placement {
    offset: [i32; 2],
    size: [f64; 2],
    monitor: Option<String>,
    pub maximized: bool,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            offset: [0, 0],
            size: [1280.0, 720.0],
            monitor: None,
            maximized: false,
        }
    }
}

impl Placement {
    pub(crate) fn read(&mut self, name: &str, value: &str) -> bool {
        match name {
            "x" => self.offset[0] = value.parse().unwrap_or_default(),
            "y" => self.offset[1] = value.parse().unwrap_or_default(),
            "width" => self.size[0] = read_dimension(value, self.size[0]),
            "height" => self.size[1] = read_dimension(value, self.size[1]),
            "monitor" => {
                self.monitor = Some(value.trim().to_owned()).filter(|name| !name.is_empty())
            }
            "maximized" => self.maximized = value.parse().unwrap_or_default(),
            _ => return false,
        }
        true
    }

    pub(crate) fn write(&self, text: &mut String) {
        let [x, y] = self.offset;
        let [width, height] = self.size;
        let _ = writeln!(
            text,
            "x={x}\ny={y}\nwidth={width}\nheight={height}\nmaximized={}",
            self.maximized
        );
        if let Some(name) = &self.monitor {
            let _ = writeln!(text, "monitor={}", name.replace(['\r', '\n'], " "));
        }
    }

    pub(crate) fn restore(&self, context: &CreationContext<'_>) -> Option<usize> {
        let window = context.winit_window()?;
        let name = self.monitor.as_ref()?;
        let (index, monitor) = window
            .available_monitors()
            .enumerate()
            .find(|(_, monitor)| monitor.name().as_ref() == Some(name))?;
        let bounds = monitor.size();
        let scale = monitor.scale_factor();
        let width = (self.size[0] * scale)
            .round()
            .clamp(1.0, f64::from(bounds.width)) as u32;
        let height = (self.size[1] * scale)
            .round()
            .clamp(1.0, f64::from(bounds.height)) as u32;
        let mut position = monitor.position();
        position.x = position
            .x
            .saturating_add(self.offset[0].clamp(0, bounds.width.saturating_sub(width) as i32));
        position.y = position
            .y
            .saturating_add(self.offset[1].clamp(0, bounds.height.saturating_sub(height) as i32));
        window.set_outer_position(position);
        let mut size = window.inner_size();
        size.width = width;
        size.height = height;
        let _ = window.request_inner_size(size);
        window.set_maximized(self.maximized);
        Some(index)
    }

    pub(crate) fn observe(&mut self, frame: &Frame) {
        let Some(window) = frame.winit_window() else {
            return;
        };
        if window.is_minimized() == Some(true) {
            return;
        }
        self.maximized = window.is_maximized();
        if self.maximized {
            return;
        }
        let (Some(monitor), Ok(position)) = (window.current_monitor(), window.outer_position())
        else {
            return;
        };
        let size = window.inner_size().to_logical::<f64>(window.scale_factor());
        if size.width <= 0.0 || size.height <= 0.0 {
            return;
        }
        let origin = monitor.position();
        let offset = [position.x - origin.x, position.y - origin.y];
        let size = [size.width, size.height];
        let monitor_name = monitor.name();
        if self.offset != offset || self.size != size || self.monitor != monitor_name {
            self.offset = offset;
            self.size = size;
            self.monitor = monitor_name;
        }
    }
}

fn read_dimension(value: &str, fallback: f64) -> f64 {
    value
        .parse::<f64>()
        .ok()
        .filter(|dimension| dimension.is_finite() && (1.0..=16_384.0).contains(dimension))
        .unwrap_or(fallback)
}
