#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Source {
    pub uv: [f32; 2],
    pub position: [f32; 2],
    pub room_shift: f32,
}

impl Source {
    pub fn for_size(size: [u32; 2]) -> Self {
        Self::resolve(size, None, None)
    }

    pub fn resolve(
        [width, height]: [u32; 2],
        anchor: Option<[f32; 2]>,
        shift_override: Option<f32>,
    ) -> Self {
        let width = f64::from(width.max(1));
        let height = f64::from(height.max(1));
        let scale = (width / 1280.0).max(height / 720.0);
        let room_shift = shift_override
            .filter(|shift| shift.is_finite())
            .map_or_else(|| (height * 0.14).min(126.0), f64::from);
        if let Some([u, v]) = anchor {
            let u = u.clamp(0.02, 0.98);
            let v = v.clamp(0.02, 0.96);
            return Self {
                uv: [u, v],
                position: [u * width as f32, (1.0 - v) * height as f32],
                room_shift: room_shift as f32,
            };
        }
        let x = (width - 1280.0 * scale) * 0.5 + 638.0 * scale;
        let y = (height - 720.0 * scale) * 0.5 + 344.0 * scale + room_shift;
        Self {
            uv: [(x / width) as f32, (1.0 - y / height) as f32],
            position: [x as f32, y as f32],
            room_shift: room_shift as f32,
        }
    }
}
