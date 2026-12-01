fn photo_row(xs: vec3f, y: f32, weights: vec3f) -> vec3f {
    let left = textureSampleLevel(tex_a, linear_sampler, vec2f(xs.x, y), 0.0).rgb;
    let middle = textureSampleLevel(tex_a, linear_sampler, vec2f(xs.y, y), 0.0).rgb;
    let right = textureSampleLevel(tex_a, linear_sampler, vec2f(xs.z, y), 0.0).rgb;
    return left * weights.x + middle * weights.y + right * weights.z;
}

fn sharp_photo(uv: vec2f, size: vec2f) -> vec3f {
    let pixel = uv * size - 0.5;
    let center = floor(pixel) + 0.5;
    let f = fract(pixel);
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let middle_weight = w1 + w2;
    let low = (center - 1.0) / size;
    let middle = (center + w2 / middle_weight) / size;
    let high = (center + 2.0) / size;
    let xs = vec3f(low.x, middle.x, high.x);
    let weights = vec3f(w0.x, middle_weight.x, w3.x);
    let color = photo_row(xs, low.y, weights) * w0.y
        + photo_row(xs, middle.y, weights) * middle_weight.y
        + photo_row(xs, high.y, weights) * w3.y;
    return clamp(color, vec3f(0.0), vec3f(1.0));
}

fn photo_at(window_uv: vec2f, size: vec2f, lod: f32) -> vec3f {
    let uv = (window_uv - 0.5) * p[0].xy + 0.5;
    if p[1].z <= 0.5 && lod <= 0.0 {
        return sharp_photo(uv, size);
    }
    return textureSampleLevel(tex_a, linear_sampler, uv, lod).rgb;
}

@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    if p[1].w >= 1.0 {
        return vec4f(0.0, 0.0, 0.0, 1.0);
    }
    let size = vec2f(textureDimensions(tex_a));
    var lod = 0.0;
    if p[1].z <= 0.5 {
        let footprint = size * p[0].xy / p[1].xy;
        lod = max(log2(max(footprint.x, footprint.y)), 0.0);
    }
    let window_uv = texture_uv(vertex.uv);
    let local_y = window_uv.y - p[0].w;
    let lighting = p[0].z;
    if local_y >= 0.17 && local_y <= 1.0 {
        return vec4f(photo_at(vec2f(window_uv.x, local_y), size, lod) * lighting, 1.0);
    }
    let background = photo_at(window_uv, size, lod) * lighting;
    if local_y <= 0.0 || local_y > 1.0 {
        return vec4f(background, 1.0);
    }
    let shifted = photo_at(vec2f(window_uv.x, local_y), size, lod) * lighting;
    return vec4f(mix(background, shifted, clamp(local_y / 0.17, 0.0, 1.0)), 1.0);
}
