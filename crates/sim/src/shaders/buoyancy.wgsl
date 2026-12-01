fn air_cell(point: vec2f, time: f32, frequency: vec2f, rate: vec2f) -> vec2f {
    let phase_x = point.x * frequency.x + time * rate.x;
    let phase_y = point.y * frequency.y + time * rate.y;
    let flow = vec2f(
        frequency.y * sin(phase_x) * cos(phase_y),
        -frequency.x * cos(phase_x) * sin(phase_y),
    );
    return flow / (frequency.x + frequency.y);
}

fn room_air(point: vec2f, time: f32) -> vec2f {
    let frequency = p[2].x;
    let randomness = p[2].y;
    let breakup = p[2].z;
    var air: vec2f;
    var irregular_air: vec2f;
    // Keep the fixed-frequency evaluation used by the default look.
    if frequency == 1.0 {
        air = air_cell(point, time, vec2f(4.7, 6.1), vec2f(0.11, -0.07));
        air += air_cell(point + vec2f(0.17, -0.09), time,
            vec2f(9.3, 11.7), vec2f(-0.061, 0.083)) * mix(0.12, 0.68, breakup);
        air += air_cell(point + vec2f(-0.11, 0.21), time,
            vec2f(17.1, 15.3), vec2f(0.037, 0.049)) * mix(0.03, 0.38, breakup);
        irregular_air = air_cell(point + vec2f(0.37, 0.13), time,
            vec2f(22.7, 19.9), vec2f(-0.029, 0.071));
        irregular_air += air_cell(point + vec2f(-0.29, 0.33), time,
            vec2f(29.3, 25.1), vec2f(0.053, -0.017)) * 0.52;
    } else {
        air = air_cell(point, time,
            vec2f(4.7, 6.1 * frequency), vec2f(0.11, -0.07));
        air += air_cell(point + vec2f(0.17, -0.09), time,
            vec2f(9.3, 11.7 * frequency), vec2f(-0.061, 0.083)) * mix(0.12, 0.68, breakup);
        air += air_cell(point + vec2f(-0.11, 0.21), time,
            vec2f(17.1, 15.3 * frequency), vec2f(0.037, 0.049)) * mix(0.03, 0.38, breakup);
        irregular_air = air_cell(point + vec2f(0.37, 0.13), time,
            vec2f(22.7, 19.9 * frequency), vec2f(-0.029, 0.071));
        irregular_air += air_cell(point + vec2f(-0.29, 0.33), time,
            vec2f(29.3, 25.1 * frequency), vec2f(0.053, -0.017)) * 0.52;
    }
    let pulse = select(
        0.72 + 0.28 * sin(time * 0.031 + sin(time * 0.013) * 1.9),
        p[6].x,
        p[5].z > 0.5,
    );
    air += irregular_air * randomness * pulse * mix(0.18, 1.15, breakup);
    return air * vec2f(p[2].w, p[3].x);
}

fn apply_draft(initial: vec2f, point: vec2f, uv_y: f32, maturity: f32) -> vec2f {
    let time = p[0].x;
    let dt = p[0].y;
    let air_strength = p[1].z;
    let randomness = p[2].y;
    var velocity = initial;
    var breeze = p[6].y;
    if p[5].z <= 0.5 {
        breeze = sin(time * 0.085 + 0.82
            + sin(time * 0.021 + 1.7) * (0.46 + randomness * 0.72));
        breeze += sin(time * -0.037 + 2.35) * (0.16 + randomness * 0.34);
        breeze += p[4].z * 1.35;
    }
    breeze += sin(uv_y * 5.1 + time * 0.029 + 4.2) * randomness * 0.20 * maturity;
    velocity.x += breeze * p[4].y * dt * mix(0.035, 1.0, maturity);

    var draft = sin(time * 0.043 + point.x * 4.3 + point.y * 3.1 + 2.4);
    draft += sin(time * -0.031 + point.x * 7.3 + point.y * 5.1 + 1.2) * 0.42;
    velocity.y += draft * p[3].w * air_strength * dt * 0.32;
    if p[4].x != 0.0 {
        var sweep = p[6].z;
        if p[5].z <= 0.5 {
            sweep = sin(time * 0.19 + sin(time * 0.071) * 0.83 + 0.7);
            sweep += sin(time * -0.053 + 2.1) * 0.24;
        }
        velocity.x += sweep * p[4].x * air_strength * dt * 0.004;
    }
    return velocity;
}

@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    let uv = vertex.uv;
    let time = p[0].x;
    let dt = p[0].y;
    let aspect = p[1].x;
    let air_strength = p[1].z;
    let randomness = p[2].y;
    var velocity = read_linear(tex_a, uv).xy;
    let smoke = read_linear(tex_b, uv);
    let density = min(smoke.r, 2.0);
    let smoke_presence = smoothstep(0.002, 0.075, density);
    let freshness = clamp(smoke.b / max(smoke.r, 0.0005), 0.0, 1.0);
    let carried_maturity = 1.0 - freshness;
    let material_blend = p[5].x * smoke_presence;
    let rise = max(uv.y - p[1].y, 0.0);

    // The whole field follows streamfunction gradients.
    let phase = p[1].w * (1.0 - p[4].x);
    var point = vec2f((uv.x - 0.5) * aspect, uv.y) + vec2f(phase, -phase * 0.63);
    let warp = vec2f(
        sin(time * 0.027 + uv.y * 8.7 + 1.4),
        sin(time * -0.019 + uv.x * aspect * 7.1 + 3.2),
    );
    point += warp * randomness * 0.11;
    let height_air_maturity = smoothstep(0.05, 0.30, rise);
    let thermal_air_maturity = smoothstep(0.08, 0.72, carried_maturity);
    let air_maturity = mix(p[3].y, 1.0,
        mix(height_air_maturity, thermal_air_maturity, material_blend));
    velocity += room_air(point, time) * air_strength * dt * air_maturity * 0.060;

    let breeze_maturity = mix(
        smoothstep(0.045, 0.36, rise), smoothstep(0.14, 0.78, carried_maturity), material_blend,
    );
    velocity = apply_draft(velocity, point, uv.y, breeze_maturity);

    let height_young = 1.0 - smoothstep(0.09, 0.25, rise);
    let thermal_young = 1.0 - smoothstep(0.10, 0.58, carried_maturity);
    let young = mix(height_young, thermal_young, material_blend);
    var source_drift = p[6].w;
    if p[5].z <= 0.5 {
        source_drift = sin(time * 0.12 + sin(time * 0.043) * 1.3 + 0.9);
        source_drift += randomness * (
            sin(time * 0.071 + 2.3) * 0.34 + sin(time * 0.019 + 4.1) * 0.20
        );
    }
    velocity.x += source_drift * density * p[0].w * dt * 0.025 * young;
    let thermal_lift = mix(1.0, mix(1.0 - p[5].y, 1.0, freshness), material_blend);
    velocity.y += density * p[0].z * p[3].z * dt * thermal_lift;
    velocity.x /= 1.0 + p[4].w * dt;
    return vec4f(velocity, 0.0, 1.0);
}
