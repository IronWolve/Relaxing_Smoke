use std::sync::atomic::{AtomicU64, Ordering};

use wgpu::{
    Device, Extent3d, Origin3d, Queue, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect,
    TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView,
    TextureViewDescriptor,
};

static NEXT_REVISION: AtomicU64 = AtomicU64::new(1);

pub struct RoomImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub(crate) struct Room {
    pub(crate) texture: TextureView,
    pub(crate) size: [u32; 2],
    pub(crate) revision: u64,
}

impl Room {
    pub(crate) fn new(device: &Device, queue: &Queue, image: &RoomImage) -> Self {
        let size = [image.width, image.height];
        assert!(image.width > 0 && image.height > 0);
        assert_eq!(
            image.rgba.len(),
            image.width as usize * image.height as usize * 4
        );
        let levels = image.width.max(image.height).ilog2() + 1;
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("room photo"),
            size: extent(size),
            mip_level_count: levels,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let upload = |level, size: [u32; 2], rgba: &[u8]| {
            queue.write_texture(
                TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: Origin3d::ZERO,
                    aspect: TextureAspect::All,
                },
                rgba,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size[0] * 4),
                    rows_per_image: None,
                },
                extent(size),
            );
        };
        upload(0, size, &image.rgba);
        let mut mip = Vec::new();
        let mut mip_size = size;
        for level in 1..levels {
            let next_size = mip_size.map(|value| (value / 2).max(1));
            let source = if level == 1 { &image.rgba } else { &mip };
            mip = downsample(source, mip_size, next_size);
            mip_size = next_size;
            upload(level, mip_size, &mip);
        }
        Self {
            texture: texture.create_view(&TextureViewDescriptor::default()),
            size,
            revision: NEXT_REVISION.fetch_add(1, Ordering::Relaxed),
        }
    }
}

fn extent([width, height]: [u32; 2]) -> Extent3d {
    Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

fn downsample(
    source: &[u8],
    [width, height]: [u32; 2],
    [next_width, next_height]: [u32; 2],
) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(next_width as usize * next_height as usize * 4);
    for y in 0..next_height {
        let top = y * height / next_height;
        let bottom = (y + 1) * height / next_height;
        for x in 0..next_width {
            let left = x * width / next_width;
            let right = (x + 1) * width / next_width;
            let count = (right - left) * (bottom - top);
            let mut sum = [0u32; 4];
            for sy in top..bottom {
                for sx in left..right {
                    let i = (sy as usize * width as usize + sx as usize) * 4;
                    for (total, value) in sum.iter_mut().zip(&source[i..i + 4]) {
                        *total += u32::from(*value);
                    }
                }
            }
            rgba.extend(sum.map(|value| ((value + count / 2) / count) as u8));
        }
    }
    rgba
}
