@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    let uv = vertex.uv;
    let velocity = read_linear(tex_d, uv).xy;
    let departure = uv - p[0].x * velocity * texel_size(tex_d);
    if p[1].y > 0.5 && outside_view(departure) {
        return vec4f(0.0);
    }

    let forward = read_linear(tex_b, uv);
    let texel = texel_size(tex_a);
    if p[2].x > 0.5 {
        if any(departure < texel) || any(departure > vec2f(1.0) - texel) {
            return diffuse_and_cool(forward, tex_a, departure, uv.y);
        }
        let corrected = forward + 0.5 * (read_linear(tex_a, uv) - read_linear(tex_c, uv));
        let dims = vec2i(textureDimensions(tex_a));
        let pixel = texture_uv(departure) * vec2f(dims) - 0.5;
        let base = clamp(vec2i(floor(pixel)), vec2i(0), dims - vec2i(1));
        let next = min(base + vec2i(1), dims - vec2i(1));
        let c00 = textureLoad(tex_a, base, 0);
        let c10 = textureLoad(tex_a, vec2i(next.x, base.y), 0);
        let c01 = textureLoad(tex_a, vec2i(base.x, next.y), 0);
        let c11 = textureLoad(tex_a, next, 0);
        let lo = min(min(c00, c10), min(c01, c11));
        let hi = max(max(c00, c10), max(c01, c11));
        let bounded = mix(forward, clamp(corrected, lo, hi), p[1].z);
        return diffuse_and_cool(bounded, tex_a, departure, uv.y);
    }

    let corrected = forward + 0.5 * (read_linear(tex_a, uv) - read_linear(tex_c, uv));
    let taps = stencil(departure, texel);
    let center = read_linear(tex_a, departure);
    let right = read_linear(tex_a, taps.right);
    let left = read_linear(tex_a, taps.left);
    let top = read_linear(tex_a, taps.top);
    let bottom = read_linear(tex_a, taps.bottom);
    let lo = min(min(min(min(center, right), left), top), bottom);
    let hi = max(max(max(max(center, right), left), top), bottom);
    let bounded = mix(forward, clamp(corrected, lo, hi), p[1].z);
    return diffuse_and_cool(bounded, tex_a, departure, uv.y);
}
