@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    let taps = stencil(vertex.uv, texel_size(tex_a));
    let left = read_nearest(tex_a, taps.left).x;
    let right = read_nearest(tex_a, taps.right).x;
    let top = read_nearest(tex_a, taps.top).x;
    let bottom = read_nearest(tex_a, taps.bottom).x;
    let velocity = read_linear(tex_b, vertex.uv).xy - vec2f(right - left, top - bottom);
    return vec4f(velocity, 0.0, 1.0);
}
