@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    let taps = stencil(vertex.uv, texel_size(tex_a));
    var left = read_nearest(tex_a, taps.left).x;
    var right = read_nearest(tex_a, taps.right).x;
    var top = read_nearest(tex_a, taps.top).x;
    var bottom = read_nearest(tex_a, taps.bottom).x;
    if p[0].x > 0.5 {
        left = select(left, 0.0, taps.left.x < 0.0);
        right = select(right, 0.0, taps.right.x > 1.0);
        top = select(top, 0.0, taps.top.y > 1.0);
        bottom = select(bottom, 0.0, taps.bottom.y < 0.0);
    }
    var velocity = read_linear(tex_b, vertex.uv).xy - vec2f(right - left, top - bottom);
    if p[0].y > 0.5 {
        if taps.left.x < 0.0 || taps.right.x > 1.0 {
            velocity.x = 0.0;
        }
        if taps.bottom.y < 0.0 || taps.top.y > 1.0 {
            velocity.y = 0.0;
        }
    }
    return vec4f(velocity, 0.0, 1.0);
}
