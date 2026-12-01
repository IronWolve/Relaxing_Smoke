@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    let taps = stencil(vertex.uv, texel_size(tex_a));
    var left = read_linear(tex_a, taps.left).x;
    var right = read_linear(tex_a, taps.right).x;
    var top = read_linear(tex_a, taps.top).y;
    var bottom = read_linear(tex_a, taps.bottom).y;
    if p[0].x < 0.5 {
        let center = read_linear(tex_a, vertex.uv).xy;
        left = select(left, -center.x, taps.left.x < 0.0);
        right = select(right, -center.x, taps.right.x > 1.0);
        top = select(top, -center.y, taps.top.y > 1.0);
        bottom = select(bottom, -center.y, taps.bottom.y < 0.0);
    }
    return vec4f(0.5 * (right - left + top - bottom), 0.0, 0.0, 1.0);
}
