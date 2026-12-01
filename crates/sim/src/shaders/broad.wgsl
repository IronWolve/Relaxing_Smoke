fn dye_green(uv: vec2f, displacement: vec2f) -> f32 {
    let alpha = p[2].z;
    if alpha >= 0.9999 {
        return read_linear(tex_a, uv).g;
    }
    if alpha <= 0.0001 {
        return read_linear(tex_b, uv).g;
    }
    let previous = read_linear(tex_b, uv - displacement * alpha).g;
    let current = read_linear(tex_a, uv + displacement * (1.0 - alpha)).g;
    return mix(previous, current, alpha);
}

fn axis_green(uv: vec2f, step: vec2f, displacement: vec2f) -> f32 {
    let taps = stencil(uv, step);
    return dye_green(taps.left, displacement) + dye_green(taps.right, displacement)
        + dye_green(taps.top, displacement) + dye_green(taps.bottom, displacement);
}

@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    let uv = vertex.uv;
    let alpha = p[2].z;
    var displacement = vec2f(0.0);
    if alpha > 0.0001 && alpha < 0.9999 && p[3].x > 0.5 {
        let tip_offset = (uv - p[0].xy) * vec2f(p[0].z, 1.0);
        let tip_taper = select(1.0, smoothstep(0.004, 0.032, length(tip_offset)), p[3].z > 0.5);
        displacement = read_linear(tex_c, uv).xy * p[2].w * texel_size(tex_c) * tip_taper;
    }
    let scale = max(p[3].y, 1.0);
    let texel = texel_size(tex_a) * scale;
    let source_y = p[0].y;
    let softness = p[0].w;
    let maturity = smoothstep(source_y + p[1].x, source_y + p[1].y, uv.y);
    let center_weight = mix(p[1].z, 0.26, maturity);
    let immediate_weight = mix(p[1].w, 0.10, maturity);
    let near_weight = mix(p[2].x, 0.050, maturity);
    let veil_weight = mix(p[2].y, 0.025, maturity);
    let center = dye_green(uv, displacement);
    let immediate = axis_green(uv, texel, displacement);
    var broad = center * center_weight + immediate * immediate_weight;
    if near_weight != 0.0 {
        broad += axis_green(uv, texel * (1.0 + softness * 4.0), displacement) * near_weight;
    }
    if veil_weight != 0.0 {
        broad += axis_green(uv, texel * (5.0 + softness * 8.0), displacement) * veil_weight;
    }
    return vec4f(broad, 0.0, 0.0, 1.0);
}
