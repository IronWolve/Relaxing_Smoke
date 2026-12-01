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

fn sample_bspline(field: texture_2d<f32>, uv: vec2f) -> vec4f {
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

fn sharp_row(xs: vec3f, y: f32, weights: vec3f) -> f32 {
    let left = textureSampleLevel(tex_b, linear_sampler, vec2f(xs.x, y), 0.0).r;
    let middle = textureSampleLevel(tex_b, linear_sampler, vec2f(xs.y, y), 0.0).r;
    let right = textureSampleLevel(tex_b, linear_sampler, vec2f(xs.z, y), 0.0).r;
    return left * weights.x + middle * weights.y + right * weights.z;
}

fn reconstructed_broad(uv: vec2f) -> f32 {
    let base_broad = sample_bspline(tex_b, uv).r;
    if p[3].w <= 0.5 {
        return base_broad;
    }
    let dims = vec2i(textureDimensions(tex_b));
    let size = vec2f(dims);
    let pixel = texture_uv(uv) * size - 0.5;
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
    let crisp = sharp_row(xs, low.y, weights) * w0.y
        + sharp_row(xs, middle.y, weights) * middle_weight.y
        + sharp_row(xs, high.y, weights) * w3.y;
    let base = clamp(vec2i(floor(pixel)), vec2i(0), dims - vec2i(1));
    let next = min(base + vec2i(1), dims - vec2i(1));
    let c00 = textureLoad(tex_b, base, 0).r;
    let c10 = textureLoad(tex_b, vec2i(next.x, base.y), 0).r;
    let c01 = textureLoad(tex_b, vec2i(base.x, next.y), 0).r;
    let c11 = textureLoad(tex_b, next, 0).r;
    let lo = min(min(c00, c10), min(c01, c11));
    let hi = max(max(c00, c10), max(c01, c11));
    return mix(base_broad, clamp(crisp, lo, hi), 0.55);
}

fn strict_broad(uv: vec2f) -> f32 {
    let texel = texel_size(tex_a);
    let source_y = p[0].w;
    let softness = p[2].w;
    let maturity = smoothstep(source_y + p[1].x, source_y + p[1].y, uv.y);
    let center = read_linear(tex_a, uv).g;
    let taps = stencil(uv, texel);
    let immediate = read_linear(tex_a, taps.left).g + read_linear(tex_a, taps.right).g
        + read_linear(tex_a, taps.top).g + read_linear(tex_a, taps.bottom).g;
    var broad = center * mix(p[1].z, 0.26, maturity) + immediate * mix(p[1].w, 0.10, maturity);
    let near_weight = mix(p[2].x, 0.050, maturity);
    if near_weight != 0.0 {
        let near = stencil(uv, texel * (1.0 + softness * 4.0));
        broad += (read_linear(tex_a, near.left).g + read_linear(tex_a, near.right).g
            + read_linear(tex_a, near.top).g + read_linear(tex_a, near.bottom).g) * near_weight;
    }
    let veil_weight = mix(p[2].y, 0.025, maturity);
    if veil_weight != 0.0 {
        let veil = stencil(uv, texel * (5.0 + softness * 8.0));
        broad += (read_linear(tex_a, veil.left).g + read_linear(tex_a, veil.right).g
            + read_linear(tex_a, veil.top).g + read_linear(tex_a, veil.bottom).g) * veil_weight;
    }
    return broad;
}

fn rounded_box(pixel: vec2f, bounds: vec4f, radius: f32) -> f32 {
    if bounds.z <= bounds.x {
        return 1000.0;
    }
    let half_size = 0.5 * (bounds.zw - bounds.xy) - vec2f(radius);
    let offset = abs(pixel - 0.5 * (bounds.xy + bounds.zw)) - max(half_size, vec2f(0.0));
    return length(max(offset, vec2f(0.0))) + min(max(offset.x, offset.y), 0.0) - radius;
}

fn cover_uv(point: vec2f) -> vec2f {
    return (point - 0.5) * p[4].xy + 0.5;
}

fn blurred_room(uv: vec2f, lod: f32) -> vec3f {
    let window_uv = texture_uv(uv);
    let local_y = window_uv.y - p[3].y;
    let lighting = p[3].x;
    if local_y >= 0.17 && local_y <= 1.0 {
        return textureSampleLevel(tex_d, linear_sampler, cover_uv(vec2f(window_uv.x, local_y)), lod).rgb * lighting;
    }
    let bg = textureSampleLevel(tex_d, linear_sampler, cover_uv(window_uv), lod).rgb * lighting;
    if local_y <= 0.0 || local_y > 1.0 {
        return bg;
    }
    let shifted = textureSampleLevel(tex_d, linear_sampler, cover_uv(vec2f(window_uv.x, local_y)), lod).rgb * lighting;
    return mix(bg, shifted, clamp(local_y / 0.17, 0.0, 1.0));
}

fn gradient_noise(pixel: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2f(0.06711056, 0.00583715))));
}

fn quantization_offset(pixel: vec2f) -> f32 {
    if p[3].w > 0.5 {
        return (gradient_noise(pixel) - gradient_noise(pixel + vec2f(17.0, 31.0))) / 255.0;
    }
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
    if debug > 2.5 && debug < 3.5 {
        let smoke = select(sample_bspline(tex_a, uv), read_linear(tex_a, uv), p[3].z > 0.5);
        let presence = smoothstep(0.002, 0.075, smoke.r);
        let freshness = clamp(smoke.b / max(smoke.r, 0.0005), 0.0, 1.0);
        return surface_color(vec3f(freshness * presence), 1.0);
    }
    if debug > 0.5 && debug < 1.5 {
        let smoke = select(sample_bspline(tex_a, uv), read_linear(tex_a, uv), p[3].z > 0.5);
        return surface_color(vec3f(clamp(smoke.g * 0.65, 0.0, 1.0)), 1.0);
    }
    let broad = select(reconstructed_broad(uv), strict_broad(uv), p[3].z > 0.5);
    let upper = smoothstep(p[0].w + 0.26, p[0].w + 0.58, uv.y);
    let alpha = clamp((1.0 - exp(-max(broad, 0.0) * 3.05)) * p[0].x * mix(1.0, p[2].z, upper), 0.0, 0.62);
    if debug > 1.5 {
        return surface_color(vec3f(alpha), 1.0);
    }
    let tint = mix(vec3f(0.77, 0.84, 0.88), vec3f(1.0, 0.91, 0.80), p[0].y);
    if p[4].w >= 2.5 {
        return surface_color(tint * alpha, alpha);
    }
    if p[4].w >= 1.5 {
        return surface_color(tint, alpha);
    }
    let coords = clamp(vec2i(vertex.position.xy), vec2i(0), vec2i(textureDimensions(tex_c)) - vec2i(1));
    let room = select(textureLoad(tex_c, coords, 0).rgb, vec3f(0.0), p[4].w >= 0.5);
    var color = mix(room, tint, alpha);
    if p[5].z > 0.01 && p[4].w < 0.5 {
        let radius = max(p[5].w, 1.0);
        let bar = smoothstep(0.5, -0.5, rounded_box(vertex.position.xy, p[6], radius));
        let panel = smoothstep(0.5, -0.5, rounded_box(vertex.position.xy, p[7], radius));
        let mask = p[5].z * max(bar, panel);
        if mask > 0.001 {
            let lod = select(3.5, 4.0, panel > bar);
            let soft_smoke = clamp((1.0 - exp(-max(read_linear(tex_b, uv).r, 0.0) * 2.6)) * p[0].x, 0.0, 0.56);
            let blurred = mix(blurred_room(uv, lod), tint, soft_smoke);
            let luma = dot(blurred, vec3f(0.299, 0.587, 0.114));
            color = mix(color, mix(vec3f(luma), blurred, 0.76), mask);
        }
    }
    if p[3].z <= 0.5 {
        color += vec3f(quantization_offset(vertex.position.xy));
    }
    return surface_color(clamp(color, vec3f(0.0), vec3f(1.0)), 1.0);
}
