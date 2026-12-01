@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    let taps = stencil(vertex.uv, texel_size(tex_a));
    let left = read_linear(tex_a, taps.left).y;
    let right = read_linear(tex_a, taps.right).y;
    let top = read_linear(tex_a, taps.top).x;
    let bottom = read_linear(tex_a, taps.bottom).x;
    return vec4f(0.5 * (right - left - top + bottom), 0.0, 0.0, 1.0);
}
