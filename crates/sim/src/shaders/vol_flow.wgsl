fn cell_pair(point: vec2f, time: f32, frequency: vec2f, rate: vec2f) -> vec2f {
    let px = point.x * frequency.x + time * rate.x;
    let py = point.y * frequency.y + time * rate.y;
    let flow = vec2f(
        frequency.y * sin(px) * cos(py),
        -frequency.x * cos(px) * sin(py),
    );
    return flow / (frequency.x + frequency.y);
}

fn room_air3(pos: vec3f, time: f32) -> vec3f {
    let freq = p[2].x;
    let randomness = p[2].y;
    let breakup = p[2].z;
    let curls_amt = p[7].w;
    let xy = pos.xy;
    let zy = vec2f(pos.z, pos.y);
    let xz = vec2f(pos.x, pos.z);

    let z_mod1 = 0.64 + 0.36 * cos(pos.z * 5.3 + time * 0.041 + 0.6);
    let z_mod2 = 0.58 + 0.42 * cos(pos.z * 9.7 - time * 0.057 + 1.9);
    var lateral_xy = cell_pair(xy, time, vec2f(4.7, 6.1 * freq), vec2f(0.11, -0.07)) * z_mod1;
    lateral_xy += cell_pair(xy + vec2f(0.17, -0.09), time,
        vec2f(9.3, 11.7 * freq), vec2f(-0.061, 0.083)) * z_mod2 * mix(0.12, 0.68, breakup);
    lateral_xy += cell_pair(xy + vec2f(-0.11, 0.21), time,
        vec2f(17.1, 15.3 * freq), vec2f(0.037, 0.049)) * mix(0.03, 0.38, breakup);

    let x_mod1 = 0.62 + 0.38 * cos(pos.x * 5.1 - time * 0.037 + 1.2);
    let x_mod2 = 0.56 + 0.44 * cos(pos.x * 10.3 + time * 0.051 + 2.5);
    var depth_zy = cell_pair(zy + vec2f(0.23, 0.07), time,
        vec2f(5.3, 6.4 * freq), vec2f(-0.089, 0.063)) * x_mod1;
    depth_zy += cell_pair(zy + vec2f(-0.19, 0.15), time,
        vec2f(10.7, 12.1 * freq), vec2f(0.054, -0.074)) * x_mod2 * mix(0.14, 0.70, breakup);

    var swirl_xz = cell_pair(xz + vec2f(0.09, -0.13), time,
        vec2f(6.9 * freq, 7.3 * freq), vec2f(0.079, -0.067));
    swirl_xz += cell_pair(xz + vec2f(-0.27, 0.19), time,
        vec2f(13.7 * freq, 14.3 * freq), vec2f(-0.047, 0.059)) * mix(0.15, 0.62, breakup);

    var irreg_xy = cell_pair(xy + vec2f(0.37, 0.13), time,
        vec2f(22.7, 19.9 * freq), vec2f(-0.029, 0.071));
    var irreg_zy = cell_pair(zy + vec2f(-0.31, 0.27), time,
        vec2f(21.3, 18.7 * freq), vec2f(0.043, -0.033));

    let pulse = p[6].x;
    let smoothness = p[8].w;
    let curl_amt = p[8].y;
    let irreg_scale = randomness * pulse * mix(0.18, 1.35, breakup) * (1.28 - 0.82 * smoothness);
    lateral_xy += irreg_xy * irreg_scale;
    depth_zy += irreg_zy * irreg_scale;

    let helical = (0.20 + 1.05 * curls_amt) * (0.25 + 0.95 * curl_amt) * cos(pos.y * 5.7 - time * 0.08);
    let rot_scale = 0.28 + 0.92 * curl_amt;
    let vx = (lateral_xy.x * rot_scale + swirl_xz.x * helical) * p[2].w;
    let vy = (lateral_xy.y * 0.65 + depth_zy.y * 0.55) * p[3].x * rot_scale;
    let vz = (depth_zy.x * 0.78 * rot_scale + swirl_xz.y * helical * 0.82) * p[2].w;
    return vec3f(vx, vy, vz);
}

@compute @workgroup_size(8, 8, 4)
fn curl3d(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(out_tex);
    if any(gid >= dims) {
        return;
    }
    let uvw = voxel_uvw(gid, dims);
    let taps = stencil3(uvw, texel_size3(tex_a));
    let left = read_linear3(tex_a, taps.left).xyz;
    let right = read_linear3(tex_a, taps.right).xyz;
    let top = read_linear3(tex_a, taps.top).xyz;
    let bottom = read_linear3(tex_a, taps.bottom).xyz;
    let front = read_linear3(tex_a, taps.front).xyz;
    let back = read_linear3(tex_a, taps.back).xyz;

    let dv_dx = 0.5 * (right - left);
    let dv_dy = 0.5 * (top - bottom);
    let dv_dz = 0.5 * (back - front);

    let omega = vec3f(
        dv_dy.z - dv_dz.y,
        dv_dz.x - dv_dx.z,
        dv_dx.y - dv_dy.x,
    );
    let diag = vec3f(dv_dx.x, dv_dy.y, dv_dz.z);
    let shear = vec3f(dv_dy.x + dv_dx.y, dv_dz.y + dv_dy.z, dv_dx.z + dv_dz.x);
    let strain = sqrt(dot(diag, diag) + 0.5 * dot(shear, shear));
    let mag = length(omega);
    let swirl = clamp((mag / (mag + 0.55 * strain + 0.0001)) * 1.20, 0.54, 1.12);
    textureStore(out_tex, vec3i(gid), vec4f(omega, swirl));
}

@compute @workgroup_size(8, 8, 4)
fn vorticity3d(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(out_tex);
    if any(gid >= dims) {
        return;
    }
    let uvw = voxel_uvw(gid, dims);
    let taps = stencil3(uvw, texel_size3(tex_b));
    let wl = length(read_nearest3(tex_b, taps.left).xyz);
    let wr = length(read_nearest3(tex_b, taps.right).xyz);
    let wt = length(read_nearest3(tex_b, taps.top).xyz);
    let wb = length(read_nearest3(tex_b, taps.bottom).xyz);
    let wf = length(read_nearest3(tex_b, taps.front).xyz);
    let wk = length(read_nearest3(tex_b, taps.back).xyz);

    let eta = 0.5 * vec3f(wr - wl, wt - wb, wk - wf);
    let dir = eta / (length(eta) + 0.0001);
    let center = read_nearest3(tex_b, uvw);
    let gate = mix(1.0, center.w, p[0].z);
    let force = cross(dir, center.xyz) * (p[0].x * gate);
    let vel = clamp(read_linear3(tex_a, uvw).xyz + force * p[0].y, vec3f(-1000.0), vec3f(1000.0));
    textureStore(out_tex, vec3i(gid), vec4f(vel, 0.0));
}

@compute @workgroup_size(8, 8, 4)
fn buoyancy3d(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(out_tex);
    if any(gid >= dims) {
        return;
    }
    let uvw = voxel_uvw(gid, dims);
    let time = p[0].x;
    let dt = p[0].y;
    let aspect = p[1].x;
    let air_strength = p[1].z;
    let randomness = p[2].y;
    let depth_ext = p[5].w;

    var vel = read_linear3(tex_a, uvw).xyz;
    let dz_probe = vec3f(0.0, 0.0, texel_size3(tex_a).z * 0.45);
    let dx_probe = vec3f(texel_size3(tex_a).x * 0.45, 0.0, 0.0);
    let smoke_c = read_linear3(tex_b, uvw);
    let smoke_ring = 0.25 * (
        read_linear3(tex_b, uvw + dz_probe) + read_linear3(tex_b, uvw - dz_probe)
        + read_linear3(tex_b, uvw + dx_probe) + read_linear3(tex_b, uvw - dx_probe)
    );
    let smoke = max(smoke_c, mix(smoke_c, smoke_ring, 0.65));
    let density = min(smoke.r, 2.4);
    let presence = smoothstep(0.0012, 0.055, density);
    let freshness = clamp(smoke.b / max(smoke.r, 0.0005), 0.0, 1.0);
    let carried = 1.0 - freshness;
    let mat_blend = p[5].x * presence;
    let rise = max(uvw.y - p[1].y, 0.0);

    let phase = p[1].w;
    var pos = vec3f(
        (uvw.x - 0.5) * aspect + phase,
        uvw.y - phase * 0.63,
        (uvw.z - 0.5) * depth_ext + phase * 0.37,
    );
    let warp = vec3f(
        sin(time * 0.027 + uvw.y * 8.7 + 1.4),
        sin(time * -0.019 + pos.x * 7.1 + 3.2),
        sin(time * 0.023 + uvw.y * 7.9 + 2.6),
    );
    pos += warp * randomness * 0.12;

    let feeder = p[4].x;
    let spread = p[8].x;
    let curl_amt = p[8].y;
    let growth = p[8].z;
    let stem_len = mix(0.015, 0.30, feeder);
    let tip_anchor = smoothstep(-0.005, 0.032, rise);

    let h_air = smoothstep(stem_len * 0.35, stem_len + 0.16, rise);
    let t_air = smoothstep(0.05, 0.52, carried) * tip_anchor;
    let air_mat = mix(p[3].y * tip_anchor, 1.0, mix(h_air, t_air, mat_blend * 0.65));
    var air_vec = room_air3(pos, time);
    air_vec.y = max(air_vec.y, -0.45 * smoothstep(0.01, 0.10, rise));
    vel += air_vec * air_strength * dt * air_mat * 0.115;

    let h_breeze = smoothstep(0.012, 0.05 + stem_len * 0.65, rise);
    let t_breeze = smoothstep(0.04, 0.44, carried) * tip_anchor;
    let breeze_mat = max(h_breeze, t_breeze * mat_blend);
    let shear_x = sin(uvw.y * 5.3 + time * 0.21 + 4.2) * (0.14 + randomness * 0.34) * breeze_mat;
    let shear_z = cos(uvw.y * 6.1 - time * 0.24 + 1.8) * (0.16 + randomness * 0.30) * breeze_mat;
    vel.x += (p[6].y + shear_x) * p[4].y * dt * mix(0.08, 1.0, breeze_mat);
    vel.z += (p[7].x + shear_z) * p[4].y * dt * mix(0.05, 0.55, breeze_mat);

    let z_off = uvw.z - 0.50;
    let z_restore = smoothstep(0.24, 0.46, abs(z_off)) * sign(-z_off);
    vel.z += z_restore * (air_strength * 0.34 + 5.5) * dt;

    let draft = sin(time * 0.043 + pos.x * 4.3 + pos.y * 3.1 + pos.z * 3.7 + 2.4)
        + sin(time * -0.031 + pos.x * 7.3 + pos.y * 5.1 - pos.z * 5.9 + 1.2) * 0.42;
    vel.y += draft * p[3].w * air_strength * dt * 0.34 * tip_anchor;

    let young = mix(1.0 - smoothstep(stem_len * 0.4, stem_len + 0.12, rise), 1.0 - smoothstep(0.08, 0.52, carried), mat_blend * 0.5);
    vel.x += p[6].w * density * p[0].w * dt * 0.038 * young;
    vel.z += p[7].y * density * p[0].w * dt * 0.030 * young;

    let dz_c = (uvw.z - 0.5) * depth_ext;
    let dx_c = (uvw.x - p[5].z) * aspect;
    let swirl_collar = exp(-rise * 3.4) * smoothstep(0.02, 0.14, rise) * p[7].z
        * (0.20 + 1.15 * p[7].w) * (0.15 + 1.10 * curl_amt);
    vel.x += -dz_c * swirl_collar * air_strength * dt * 0.36;
    vel.z += dx_c * swirl_collar * air_strength * dt * 0.36;

    let fan_gate = smoothstep(stem_len * 0.5, stem_len + 0.25, rise) * presence;
    let radial_len = sqrt(dx_c * dx_c + dz_c * dz_c) + 0.025;
    let fan_push = spread * spread * (0.45 + 0.95 * growth) * fan_gate * dt * 4.8;
    vel.x += (dx_c / radial_len) * fan_push;
    vel.z += (dz_c / radial_len) * fan_push * 0.75;

    let thermal_lift = mix(1.0, mix(1.0 - p[5].y, 1.0, freshness), mat_blend);
    let plume_drive = pow(max(density, 0.0), 0.78) * presence * 0.52 + density * 0.48;
    vel.y += plume_drive * p[0].z * p[3].z * dt * thermal_lift;
    vel.x /= 1.0 + p[4].w * dt;
    vel.z /= 1.0 + p[4].w * 1.18 * dt;
    textureStore(out_tex, vec3i(gid), vec4f(vel, 0.0));
}

@compute @workgroup_size(8, 8, 4)
fn divergence3d(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(out_tex);
    if any(gid >= dims) {
        return;
    }
    let uvw = voxel_uvw(gid, dims);
    let taps = stencil3(uvw, texel_size3(tex_a));
    var left = read_linear3(tex_a, taps.left).x;
    var right = read_linear3(tex_a, taps.right).x;
    var top = read_linear3(tex_a, taps.top).y;
    var bottom = read_linear3(tex_a, taps.bottom).y;
    var front = read_linear3(tex_a, taps.front).z;
    var back = read_linear3(tex_a, taps.back).z;
    if p[0].x < 0.5 {
        let c = read_linear3(tex_a, uvw).xyz;
        left = select(left, -c.x, taps.left.x < 0.0);
        right = select(right, -c.x, taps.right.x > 1.0);
        top = select(top, -c.y, taps.top.y > 1.0);
        bottom = select(bottom, -c.y, taps.bottom.y < 0.0);
        front = select(front, -c.z, taps.front.z < 0.0);
        back = select(back, -c.z, taps.back.z > 1.0);
    }
    let div = 0.5 * ((right - left) + (top - bottom) + (back - front));
    textureStore(out_tex, vec3i(gid), vec4f(div, 0.0, 0.0, 0.0));
}

@compute @workgroup_size(8, 8, 4)
fn scale3d(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(out_tex);
    if any(gid >= dims) {
        return;
    }
    if p[0].x == 0.0 {
        textureStore(out_tex, vec3i(gid), vec4f(0.0));
        return;
    }
    let uvw = voxel_uvw(gid, dims);
    textureStore(out_tex, vec3i(gid), read_nearest3(tex_a, uvw) * p[0].x);
}

@compute @workgroup_size(8, 8, 4)
fn pressure3d(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(out_tex);
    if any(gid >= dims) {
        return;
    }
    let uvw = voxel_uvw(gid, dims);
    let taps = stencil3(uvw, texel_size3(tex_a));
    var left = read_nearest3(tex_a, taps.left).x;
    var right = read_nearest3(tex_a, taps.right).x;
    var top = read_nearest3(tex_a, taps.top).x;
    var bottom = read_nearest3(tex_a, taps.bottom).x;
    var front = read_nearest3(tex_a, taps.front).x;
    var back = read_nearest3(tex_a, taps.back).x;
    if p[0].x > 0.5 {
        left = select(left, 0.0, taps.left.x < 0.0);
        right = select(right, 0.0, taps.right.x > 1.0);
        top = select(top, 0.0, taps.top.y > 1.0);
        bottom = select(bottom, 0.0, taps.bottom.y < 0.0);
        front = select(front, 0.0, taps.front.z < 0.0);
        back = select(back, 0.0, taps.back.z > 1.0);
    }
    let div = read_nearest3(tex_b, uvw).x;
    let next_p = (left + right + bottom + top + front + back - div) * (1.0 / 6.0);
    textureStore(out_tex, vec3i(gid), vec4f(next_p, 0.0, 0.0, 0.0));
}

@compute @workgroup_size(8, 8, 4)
fn gradient3d(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(out_tex);
    if any(gid >= dims) {
        return;
    }
    let uvw = voxel_uvw(gid, dims);
    let taps = stencil3(uvw, texel_size3(tex_a));
    var left = read_nearest3(tex_a, taps.left).x;
    var right = read_nearest3(tex_a, taps.right).x;
    var top = read_nearest3(tex_a, taps.top).x;
    var bottom = read_nearest3(tex_a, taps.bottom).x;
    var front = read_nearest3(tex_a, taps.front).x;
    var back = read_nearest3(tex_a, taps.back).x;
    if p[0].x > 0.5 {
        left = select(left, 0.0, taps.left.x < 0.0);
        right = select(right, 0.0, taps.right.x > 1.0);
        top = select(top, 0.0, taps.top.y > 1.0);
        bottom = select(bottom, 0.0, taps.bottom.y < 0.0);
        front = select(front, 0.0, taps.front.z < 0.0);
        back = select(back, 0.0, taps.back.z > 1.0);
    }
    var vel = read_linear3(tex_b, uvw).xyz - 0.94 * vec3f(right - left, top - bottom, back - front);
    if p[0].y > 0.5 {
        if taps.left.x < 0.0 || taps.right.x > 1.0 {
            vel.x = 0.0;
        }
        if taps.bottom.y < 0.0 || taps.top.y > 1.0 {
            vel.y = 0.0;
        }
    }
    if taps.front.z < 0.0 || taps.back.z > 1.0 {
        vel.z = 0.0;
    }
    textureStore(out_tex, vec3i(gid), vec4f(vel, 0.0));
}

@compute @workgroup_size(8, 8, 4)
fn advect3d(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(out_tex);
    if any(gid >= dims) {
        return;
    }
    let uvw = voxel_uvw(gid, dims);
    let dt = p[0].x;
    let vel_texel = texel_size3(tex_a);
    let vel = read_linear3(tex_a, uvw).xyz;
    let euler = uvw - dt * vel * vel_texel;
    var departure = euler;
    let midpoint_mix = p[1].z;
    if midpoint_mix > 0.0 {
        let mid = uvw - 0.5 * dt * vel * vel_texel;
        let mid_vel = read_linear3(tex_a, mid).xyz;
        departure = mix(euler, uvw - dt * mid_vel * vel_texel, midpoint_mix);
    }
    if p[1].y > 0.5 && outside_volume(departure) {
        textureStore(out_tex, vec3i(gid), vec4f(0.0));
        return;
    }
    let sampled = read_linear3(tex_b, departure);
    textureStore(out_tex, vec3i(gid), diffuse_and_cool3(sampled, tex_b, departure, uvw.y));
}
