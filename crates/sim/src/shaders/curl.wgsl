@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    let taps = stencil(vertex.uv, texel_size(tex_a));
    let left = read_linear(tex_a, taps.left).xy;
    let right = read_linear(tex_a, taps.right).xy;
    let top = read_linear(tex_a, taps.top).xy;
    let bottom = read_linear(tex_a, taps.bottom).xy;
    let dv_dx = 0.5 * (right.y - left.y);
    let du_dy = 0.5 * (top.x - bottom.x);
    let du_dx = 0.5 * (right.x - left.x);
    let dv_dy = 0.5 * (top.y - bottom.y);
    let curl = dv_dx - du_dy;
    let strain = length(vec2f(du_dx - dv_dy, dv_dx + du_dy));
    let omega = abs(curl);
    let swirl = clamp((omega / (omega + 0.5 * strain + 0.0001)) * 1.18, 0.58, 1.10);
    return vec4f(curl, swirl, 0.0, 1.0);
}
