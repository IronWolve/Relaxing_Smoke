struct Spline {
    low: vec2f,
    high: vec2f,
    high_weight: vec2f,
}

// Pair the nonnegative cubic weights so four bilinear reads reconstruct a patch.
fn b_spline(fraction: vec2f) -> Spline {
    let square = fraction * fraction;
    let cube = square * fraction;
    let remaining = 1.0 - fraction;
    let w0 = remaining * remaining * remaining / 6.0;
    let w1 = (4.0 - 6.0 * square + 3.0 * cube) / 6.0;
    let w2 = (1.0 + 3.0 * fraction + 3.0 * square - 3.0 * cube) / 6.0;
    let w3 = cube / 6.0;
    let high_weight = w2 + w3;
    return Spline(-1.0 + w1 / (w0 + w1), 1.0 + w3 / high_weight, high_weight);
}

fn reconstructed_dye(field: texture_2d<f32>, uv: vec2f) -> vec4f {
    if p[3].z > 0.5 {
        return read_linear(field, uv);
    }
    let size = vec2f(textureDimensions(field));
    let pixel = texture_uv(uv) * size - 0.5;
    let spline = b_spline(fract(pixel));
    let center = floor(pixel) + 0.5;
    let lo = (center + spline.low) / size;
    let hi = (center + spline.high) / size;
    let top_left = textureSampleLevel(field, linear_sampler, lo, 0.0);
    let top_right = textureSampleLevel(field, linear_sampler, vec2f(hi.x, lo.y), 0.0);
    let bottom_left = textureSampleLevel(field, linear_sampler, vec2f(lo.x, hi.y), 0.0);
    let bottom_right = textureSampleLevel(field, linear_sampler, hi, 0.0);
    let top = mix(top_left, top_right, spline.high_weight.x);
    let bottom = mix(bottom_left, bottom_right, spline.high_weight.x);
    return mix(top, bottom, spline.high_weight.y);
}

fn dye_at(uv: vec2f, displacement: vec2f) -> vec4f {
    let alpha = p[3].w;
    if p[3].z > 0.5 || alpha >= 1.0 {
        return reconstructed_dye(tex_a, uv);
    }
    if alpha <= 0.0 {
        return reconstructed_dye(tex_b, uv);
    }
    let previous = reconstructed_dye(tex_b, uv - displacement * alpha);
    let current = reconstructed_dye(tex_a, uv + displacement * (1.0 - alpha));
    return mix(previous, current, alpha);
}

fn axis_density(uv: vec2f, step: vec2f, displacement: vec2f) -> f32 {
    let taps = stencil(uv, step);
    return dye_at(taps.left, displacement).g + dye_at(taps.right, displacement).g
        + dye_at(taps.top, displacement).g + dye_at(taps.bottom, displacement).g;
}

fn smoke_opacity(uv: vec2f, displacement: vec2f, center: f32) -> f32 {
    let texel = texel_size(tex_a);
    let source_y = p[0].w;
    let softness = p[2].w;
    let maturity = smoothstep(source_y + p[1].x, source_y + p[1].y, uv.y);
    let center_weight = mix(p[1].z, 0.26, maturity);
    let immediate_weight = mix(p[1].w, 0.10, maturity);
    let near_weight = mix(p[2].x, 0.050, maturity);
    let veil_weight = mix(p[2].y, 0.025, maturity);
    let immediate = axis_density(uv, texel, displacement);
    var broad = center * center_weight + immediate * immediate_weight;
    if near_weight != 0.0 {
        let near_body = axis_density(uv, texel * (1.0 + softness * 4.0), displacement);
        broad += near_body * near_weight;
    }
    if veil_weight != 0.0 {
        let old_veil = axis_density(uv, texel * (5.0 + softness * 8.0), displacement);
        broad += old_veil * veil_weight;
    }
    var opacity = (1.0 - exp(-broad * 3.05)) * p[0].x;
    let upper = smoothstep(source_y + 0.26, source_y + 0.58, uv.y);
    opacity *= mix(1.0, p[2].z, upper);
    return clamp(opacity, 0.0, 0.62);
}

fn photo_row(xs: vec3f, y: f32, weights: vec3f) -> vec3f {
    let left = textureSampleLevel(tex_d, linear_sampler, vec2f(xs.x, y), 0.0).rgb;
    let middle = textureSampleLevel(tex_d, linear_sampler, vec2f(xs.y, y), 0.0).rgb;
    let right = textureSampleLevel(tex_d, linear_sampler, vec2f(xs.z, y), 0.0).rgb;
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
    let uv = (window_uv - 0.5) * p[4].xy + 0.5;
    if p[3].z <= 0.5 && lod <= 0.0 {
        return sharp_photo(uv, size);
    }
    return textureSampleLevel(tex_d, linear_sampler, uv, lod).rgb;
}

// The backdrop and smoke are composited in display-encoded values.
fn room_color(uv: vec2f) -> vec3f {
    if p[4].w >= 1.0 {
        return vec3f(0.0);
    }
    let size = vec2f(textureDimensions(tex_d));
    var lod = 0.0;
    if p[3].z <= 0.5 {
        let footprint = size * p[4].xy / p[5].xy;
        lod = max(log2(max(footprint.x, footprint.y)), 0.0);
    }
    let window_uv = texture_uv(uv);
    let local_y = window_uv.y - p[3].y;
    let lighting = p[3].x;
    let background = photo_at(window_uv, size, lod) * lighting;
    if local_y <= 0.0 || local_y > 1.0 {
        return background;
    }
    let shifted = photo_at(vec2f(window_uv.x, local_y), size, lod) * lighting;
    return mix(background, shifted, clamp(local_y / 0.17, 0.0, 1.0));
}

fn quantization_offset(pixel: vec2f) -> f32 {
    let order = array(0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0,
        3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
    let cell = vec2u(pixel) % vec2u(4u);
    return ((order[cell.y * 4u + cell.x] + 0.5) / 16.0 - 0.5) / 255.0;
}

fn surface_color(color: vec3f, alpha: f32) -> vec4f {
    if p[4].z > 0.5 {
        let linear = select(
            pow((color + 0.055) / 1.055, vec3f(2.4)),
            color / 12.92,
            color <= vec3f(0.04045),
        );
        return vec4f(linear, alpha);
    }
    return vec4f(color, alpha);
}

@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    let uv = vertex.uv;
    let debug = p[0].z;
    var displacement = vec2f(0.0);
    if p[3].z <= 0.5 && p[3].w > 0.0 && p[3].w < 1.0 && p[5].w > 0.5 {
        displacement = read_linear(tex_c, uv).xy * p[5].z * texel_size(tex_c);
    }
    let smoke = dye_at(uv, displacement);
    if debug > 2.5 && debug < 3.5 {
        let presence = smoothstep(0.002, 0.075, smoke.r);
        let freshness = clamp(smoke.b / max(smoke.r, 0.0005), 0.0, 1.0);
        return surface_color(vec3f(freshness * presence), 1.0);
    }
    if debug > 0.5 && debug < 1.5 {
        return surface_color(vec3f(clamp(smoke.g * 0.65, 0.0, 1.0)), 1.0);
    }
    let alpha = smoke_opacity(uv, displacement, smoke.g);
    if debug > 1.5 {
        return surface_color(vec3f(alpha), 1.0);
    }
    let tint = mix(vec3f(0.77, 0.84, 0.88), vec3f(1.0, 0.91, 0.80), p[0].y);
    if p[4].w >= 2.0 {
        return surface_color(tint, alpha);
    }
    var color = mix(room_color(uv), tint, alpha);
    if p[3].z <= 0.5 {
        color += vec3f(quantization_offset(vertex.position.xy));
    }
    return surface_color(clamp(color, vec3f(0.0), vec3f(1.0)), 1.0);
}
