fn cubic_row(xs: vec3f, y: f32, weights: vec3f) -> vec4f {
    let left = textureSampleLevel(tex_b, linear_sampler, vec2f(xs.x, y), 0.0);
    let middle = textureSampleLevel(tex_b, linear_sampler, vec2f(xs.y, y), 0.0);
    let right = textureSampleLevel(tex_b, linear_sampler, vec2f(xs.z, y), 0.0);
    return left * weights.x + middle * weights.y + right * weights.z;
}

fn monotonic_cubic(uv: vec2f) -> vec4f {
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
    let sample = cubic_row(xs, low.y, weights) * w0.y
        + cubic_row(xs, middle.y, weights) * middle_weight.y
        + cubic_row(xs, high.y, weights) * w3.y;
    let base = clamp(vec2i(floor(pixel)), vec2i(0), dims - vec2i(1));
    let next = min(base + vec2i(1), dims - vec2i(1));
    let c00 = textureLoad(tex_b, base, 0);
    let c10 = textureLoad(tex_b, vec2i(next.x, base.y), 0);
    let c01 = textureLoad(tex_b, vec2i(base.x, next.y), 0);
    let c11 = textureLoad(tex_b, next, 0);
    let lo = min(min(c00, c10), min(c01, c11));
    let hi = max(max(c00, c10), max(c01, c11));
    return clamp(sample, lo, hi);
}

@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    let uv = vertex.uv;
    let dt = p[0].x;
    let velocity_texel = texel_size(tex_a);
    let velocity = read_linear(tex_a, uv).xy;
    let euler = uv - dt * velocity * velocity_texel;
    var departure = euler;
    let midpoint_mix = p[1].z;
    if midpoint_mix > 0.0 {
        let midpoint = uv - 0.5 * dt * velocity * velocity_texel;
        let midpoint_velocity = read_linear(tex_a, midpoint).xy;
        let rk2 = uv - dt * midpoint_velocity * velocity_texel;
        departure = mix(euler, rk2, midpoint_mix);
    }
    if p[1].y > 0.5 && outside_view(departure) {
        return vec4f(0.0);
    }
    var sampled = read_linear(tex_b, departure);
    if p[2].x > 0.0 {
        sampled = mix(sampled, monotonic_cubic(departure), p[2].x);
    }
    return diffuse_and_cool(sampled, tex_b, departure, uv.y);
}
