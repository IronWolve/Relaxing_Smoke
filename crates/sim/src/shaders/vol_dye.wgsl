fn sheet_splat(uvw: vec3f) -> vec3f {
    let dx = (uvw.x - p[3].z) * p[3].x;
    let dy = (uvw.y - p[3].w) * p[4].w;
    let dz = (uvw.z - p[6].w) * p[4].z;
    let cos_t = p[6].x;
    let sin_t = p[6].y;
    let dn = (dx * cos_t + dz * sin_t) * p[4].x;
    let dw = (-dx * sin_t + dz * cos_t) * p[4].y;
    let dist_sq = dn * dn + dw * dw + dy * dy;
    let radius_sq = max(p[3].y, p[6].z);
    if dist_sq > radius_sq * 14.0 {
        return vec3f(0.0);
    }
    let gaussian = exp(-dist_sq / radius_sq);
    return gaussian * p[5].rgb;
}

@compute @workgroup_size(8, 8, 4)
fn correct_splat3d(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(out_tex);
    if any(gid >= dims) {
        return;
    }
    let uvw = voxel_uvw(gid, dims);
    let added = sheet_splat(uvw);
    let vel = read_linear3(tex_d, uvw).xyz;
    let departure = uvw - p[0].x * vel * texel_size3(tex_d);
    if p[1].y > 0.5 && outside_volume(departure) {
        textureStore(out_tex, vec3i(gid), vec4f(added, 1.0));
        return;
    }

    let forward = read_linear3(tex_b, uvw);
    let texel = texel_size3(tex_a);
    let dep_clamped = vec3f(departure.xy, clamp(departure.z, texel.z * 1.05, 1.0 - texel.z * 1.05));
    if any(dep_clamped.xy < texel.xy) || any(dep_clamped.xy > vec2f(1.0) - texel.xy) {
        let base_val = diffuse_and_cool3(forward, tex_a, dep_clamped, uvw.y);
        textureStore(out_tex, vec3i(gid), vec4f(base_val.rgb + added, 1.0));
        return;
    }

    let corrected = forward + 0.5 * (read_linear3(tex_a, uv_clamp3(uvw)) - read_linear3(tex_c, uv_clamp3(uvw)));
    let idims = vec3i(textureDimensions(tex_a));
    let coord = tex_uvw(dep_clamped) * vec3f(idims) - 0.5;
    let b0 = clamp(vec3i(floor(coord)), vec3i(0), idims - vec3i(1));
    let b1 = min(b0 + vec3i(1), idims - vec3i(1));
    let c000 = textureLoad(tex_a, b0, 0);
    let c100 = textureLoad(tex_a, vec3i(b1.x, b0.y, b0.z), 0);
    let c010 = textureLoad(tex_a, vec3i(b0.x, b1.y, b0.z), 0);
    let c110 = textureLoad(tex_a, vec3i(b1.x, b1.y, b0.z), 0);
    let c001 = textureLoad(tex_a, vec3i(b0.x, b0.y, b1.z), 0);
    let c101 = textureLoad(tex_a, vec3i(b1.x, b0.y, b1.z), 0);
    let c011 = textureLoad(tex_a, vec3i(b0.x, b1.y, b1.z), 0);
    let c111 = textureLoad(tex_a, b1, 0);
    let lo0 = min(min(c000, c100), min(c010, c110));
    let lo1 = min(min(c001, c101), min(c011, c111));
    let hi0 = max(max(c000, c100), max(c010, c110));
    let hi1 = max(max(c001, c101), max(c011, c111));
    let bounded = mix(forward, clamp(corrected, min(lo0, lo1), max(hi0, hi1)), p[1].z);
    let cooled = diffuse_and_cool3(bounded, tex_a, departure, uvw.y);
    textureStore(out_tex, vec3i(gid), vec4f(cooled.rgb + added, 1.0));
}

fn uv_clamp3(uvw: vec3f) -> vec3f {
    return clamp(uvw, vec3f(0.0), vec3f(1.0));
}

@compute @workgroup_size(8, 8, 4)
fn advect_splat3d(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(out_tex);
    if any(gid >= dims) {
        return;
    }
    let uvw = voxel_uvw(gid, dims);
    let added = sheet_splat(uvw);
    let dt = p[0].x;
    let vel_texel = texel_size3(tex_a);
    let vel = read_linear3(tex_a, uvw).xyz;
    let euler = uvw - dt * vel * vel_texel;
    var departure = euler;
    if p[1].z > 0.0 {
        let mid = uvw - 0.5 * dt * vel * vel_texel;
        departure = mix(euler, uvw - dt * read_linear3(tex_a, mid).xyz * vel_texel, p[1].z);
    }
    if p[1].y > 0.5 && outside_volume(departure) {
        textureStore(out_tex, vec3i(gid), vec4f(added, 1.0));
        return;
    }
    let cooled = diffuse_and_cool3(read_linear3(tex_b, departure), tex_b, departure, uvw.y);
    textureStore(out_tex, vec3i(gid), vec4f(cooled.rgb + added, 1.0));
}

fn interp_dye(uvw: vec3f, disp: vec3f, alpha: f32) -> vec3f {
    if alpha >= 0.9999 {
        return read_linear3(tex_a, uvw).rgb;
    }
    if alpha <= 0.0001 {
        return read_linear3(tex_b, uvw).rgb;
    }
    let prev_s = read_linear3(tex_b, uvw - disp * alpha).rgb;
    let curr_s = read_linear3(tex_a, uvw + disp * (1.0 - alpha)).rgb;
    return mix(prev_s, curr_s, alpha);
}

@compute @workgroup_size(8, 8, 4)
fn prep_dye3d(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(out_tex);
    if any(gid >= dims) {
        return;
    }
    let uvw = voxel_uvw(gid, dims);
    let alpha = p[1].x;
    var disp = vec3f(0.0);
    if alpha > 0.0001 && alpha < 0.9999 && p[1].z > 0.5 {
        let tip = vec3f(
            (uvw.x - p[0].x) * p[0].z,
            uvw.y - p[0].y,
            (uvw.z - 0.50) * p[2].x,
        );
        let taper = smoothstep(0.005, 0.036, length(tip));
        disp = read_linear3(tex_c, uvw).xyz * p[1].y * texel_size3(tex_c) * taper;
    }
    let center = interp_dye(uvw, disp, alpha);
    let maturity = smoothstep(p[0].y + p[2].z, p[0].y + p[2].w, uvw.y);
    let soft_weight = maturity * max(p[0].w - 0.32, 0.0) * 0.26;
    var vis = center.g;
    if soft_weight > 0.002 && center.r > 0.0002 {
        let step_sz = texel_size3(tex_a) * max(p[2].y, 1.0) * (0.75 + 0.85 * p[0].w);
        let taps = stencil3(uvw, step_sz);
        let ring = interp_dye(taps.left, disp, alpha).g
            + interp_dye(taps.right, disp, alpha).g
            + interp_dye(taps.top, disp, alpha).g
            + interp_dye(taps.bottom, disp, alpha).g
            + interp_dye(taps.front, disp, alpha).g
            + interp_dye(taps.back, disp, alpha).g;
        vis = mix(vis, ring * (1.0 / 6.0), soft_weight);
    }
    textureStore(out_tex, vec3i(gid), vec4f(max(vis, 0.0), max(center.r, 0.0), max(center.b, 0.0), 1.0));
}

@compute @workgroup_size(8, 8, 4)
fn mip3d(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(out_tex);
    if any(gid >= dims) {
        return;
    }
    let src_dims = vec3f(textureDimensions(tex_a));
    let tc = (vec3f(gid * 2u) + 1.0) / src_dims;
    textureStore(out_tex, vec3i(gid), textureSampleLevel(tex_a, linear_sampler, tc, 0.0));
}

@compute @workgroup_size(8, 8, 4)
fn light3d(@builtin(global_invocation_id) gid: vec3u) {
    let dims = textureDimensions(out_tex);
    if any(gid >= dims) {
        return;
    }
    let uvw = voxel_uvw(gid, dims);
    let ms = read_linear3(tex_b, uvw).x;
    let center = read_linear3(tex_a, uvw).x;
    if center < 0.0003 && ms < 0.0003 {
        textureStore(out_tex, vec3i(gid), vec4f(1.0, 1.0, 0.0, 1.0));
        return;
    }
    var tau_key = 0.0;
    var pos_k = uvw;
    var step_k = p[0].xyz;
    for (var i = 0; i < 8; i++) {
        pos_k += step_k;
        if outside_volume(pos_k) {
            break;
        }
        let scale_w = 1.0 + f32(i) * 0.22;
        tau_key += read_linear3(tex_a, pos_k).x * scale_w;
        step_k *= 1.16;
    }
    var tau_sky = 0.0;
    var pos_s = uvw;
    var step_s = p[1].xyz;
    for (var j = 0; j < 6; j++) {
        pos_s += step_s;
        if outside_volume(pos_s) {
            break;
        }
        tau_sky += read_linear3(tex_a, pos_s).x * (1.0 + f32(j) * 0.25);
        step_s *= 1.18;
    }
    let t_key = exp(-tau_key * p[0].w);
    let t_sky = exp(-tau_sky * p[1].w);
    textureStore(out_tex, vec3i(gid), vec4f(t_key, t_sky, ms, 1.0));
}
