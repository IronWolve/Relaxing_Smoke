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
    return diffuse_and_cool(read_linear(tex_b, departure), tex_b, departure, uv.y);
}
