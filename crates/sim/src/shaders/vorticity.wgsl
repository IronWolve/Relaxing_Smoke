@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    let taps = stencil(vertex.uv, texel_size(tex_b));
    let left = read_nearest(tex_b, taps.left).x;
    let right = read_nearest(tex_b, taps.right).x;
    let top = read_nearest(tex_b, taps.top).x;
    let bottom = read_nearest(tex_b, taps.bottom).x;
    let center = read_nearest(tex_b, vertex.uv).xy;
    var force = 0.5 * vec2f(abs(top) - abs(bottom), abs(right) - abs(left));
    force /= length(force) + 0.0001;
    let gate = mix(1.0, center.y, p[0].z);
    force *= p[0].x * center.x * gate;
    force.y *= -1.0;
    let velocity = read_linear(tex_a, vertex.uv).xy + force * p[0].y;
    return vec4f(clamp(velocity, vec2f(-1000.0), vec2f(1000.0)), 0.0, 1.0);
}
