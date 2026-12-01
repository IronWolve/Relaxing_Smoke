#[derive(Debug, Clone, Copy)]
pub struct Source {
    pub uv: [f32; 2],
    pub position: [f32; 2],
    pub room_shift: f32,
}

impl Source {
    pub fn for_size([width, height]: [u32; 2]) -> Self {
        let width = f64::from(width.max(1));
        let height = f64::from(height.max(1));
        let scale = (width / 1280.0).max(height / 720.0);
        let room_shift = (height * 0.14).min(126.0);
        let x = (width - 1280.0 * scale) * 0.5 + 638.0 * scale;
        let y = (height - 720.0 * scale) * 0.5 + 344.0 * scale + room_shift;
        Self {
            uv: [(x / width) as f32, (1.0 - y / height) as f32],
            position: [x as f32, y as f32],
            room_shift: room_shift as f32,
        }
    }
}
