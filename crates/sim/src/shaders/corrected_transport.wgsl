@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    let uv = vertex.uv;
    let velocity = read_linear(tex_d, uv).xy;
    let departure = uv - p[0].x * velocity * texel_size(tex_d);
    if p[1].y > 0.5 && outside_view(departure) {
        return vec4f(0.0);
    }

    let forward = read_linear(tex_b, uv);
    let corrected = forward + 0.5 * (read_linear(tex_a, uv) - read_linear(tex_c, uv));
    let taps = stencil(departure, texel_size(tex_a));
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
