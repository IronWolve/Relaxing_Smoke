@group(0) @binding(0) var<uniform> p: array<vec4f, 16>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var dye_mip0: texture_3d<f32>;
@group(0) @binding(3) var dye_mip1: texture_3d<f32>;
@group(0) @binding(4) var dye_mip2: texture_3d<f32>;
@group(0) @binding(5) var light_tex: texture_3d<f32>;
@group(0) @binding(6) var backdrop_tex: texture_2d<f32>;
@group(0) @binding(7) var room_tex: texture_2d<f32>;

struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) index: u32) -> Vertex {
    let uv = array(vec2f(0.0, 0.0), vec2f(2.0, 0.0), vec2f(0.0, 2.0))[index];
    return Vertex(vec4f(uv * 2.0 - 1.0, 0.0, 1.0), uv);
}

fn tex_uv2(uv: vec2f) -> vec2f {
    return vec2f(uv.x, 1.0 - uv.y);
}

fn tex_uvw3(uvw: vec3f) -> vec3f {
    return vec3f(uvw.x, 1.0 - uvw.y, uvw.z);
}

fn gradient_noise(pixel: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2f(0.06711056, 0.00583715))));
}

fn quantization_offset(pixel: vec2f) -> f32 {
    return (gradient_noise(pixel) - gradient_noise(pixel + vec2f(17.0, 31.0))) / 255.0;
}

fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 0.001);
    return (1.0 - g2) / pow(denom, 1.5);
}

fn sample_dof_smoke(tc: vec3f, lod: f32) -> vec3f {
    if lod <= 0.03 {
        return textureSampleLevel(dye_mip0, linear_sampler, tc, 0.0).xyz;
    }
    if lod < 1.0 {
        let s0 = textureSampleLevel(dye_mip0, linear_sampler, tc, 0.0).xyz;
        let s1 = textureSampleLevel(dye_mip1, linear_sampler, tc, 0.0).xyz;
        return mix(s0, s1, lod);
    }
    let s1 = textureSampleLevel(dye_mip1, linear_sampler, tc, 0.0).xyz;
    let s2 = textureSampleLevel(dye_mip2, linear_sampler, tc, 0.0).xyz;
    return mix(s1, s2, lod - 1.0);
}

fn rounded_box(pixel: vec2f, bounds: vec4f, radius: f32) -> f32 {
    if bounds.z <= bounds.x {
        return 1000.0;
    }
    let half_size = 0.5 * (bounds.zw - bounds.xy) - vec2f(radius);
    let offset = abs(pixel - 0.5 * (bounds.xy + bounds.zw)) - max(half_size, vec2f(0.0));
    return length(max(offset, vec2f(0.0))) + min(max(offset.x, offset.y), 0.0) - radius;
}

fn cover_uv(point: vec2f) -> vec2f {
    return (point - 0.5) * p[4].xy + 0.5;
}

fn blurred_room(uv: vec2f, lod: f32) -> vec3f {
    let window_uv = tex_uv2(uv);
    let local_y = window_uv.y - p[3].y;
    let lighting = p[3].x;
    if local_y >= 0.17 && local_y <= 1.0 {
        return textureSampleLevel(room_tex, linear_sampler, cover_uv(vec2f(window_uv.x, local_y)), lod).rgb * lighting;
    }
    let bg = textureSampleLevel(room_tex, linear_sampler, cover_uv(window_uv), lod).rgb * lighting;
    if local_y <= 0.0 || local_y > 1.0 {
        return bg;
    }
    let shifted = textureSampleLevel(room_tex, linear_sampler, cover_uv(vec2f(window_uv.x, local_y)), lod).rgb * lighting;
    return mix(bg, shifted, clamp(local_y / 0.17, 0.0, 1.0));
}

fn surface_color(color: vec3f, alpha: f32) -> vec4f {
    if p[4].z > 0.5 {
        let linear = select(
            pow((color + 0.055) / 1.055, vec3f(2.4)),
            color / 12.92,
            color <= vec3f(0.04045),
        );
        return vec4f(linear, alpha);
    }
    return vec4f(color, alpha);
}

struct RayResult {
    scattered: vec3f,
    transmittance: f32,
    freshness: f32,
}

fn march_plume(uv: vec2f, pixel: vec2f) -> RayResult {
    let aspect = p[8].x;
    let depth_ext = p[8].y;
    let half_x = 0.5 * aspect;
    let half_z = 0.5 * depth_ext;
    let eye = vec3f(0.0, 0.48, -1.45);
    let focal = vec3f((uv.x - 0.5) * aspect, uv.y, 0.0);
    let ray_dir = normalize(focal - eye);

    let inv_dir = 1.0 / select(ray_dir, vec3f(1e-6), abs(ray_dir) < vec3f(1e-6));
    let bmin = vec3f(-half_x, 0.0, -half_z);
    let bmax = vec3f(half_x, 1.0, half_z);
    let t0 = (bmin - eye) * inv_dir;
    let t1 = (bmax - eye) * inv_dir;
    let tmin_v = min(t0, t1);
    let tmax_v = max(t0, t1);
    let t_enter = max(max(tmin_v.x, tmin_v.y), max(tmin_v.z, 0.0));
    let t_exit = min(min(tmax_v.x, tmax_v.y), tmax_v.z);
    if t_exit <= t_enter {
        return RayResult(vec3f(0.0), 1.0, 0.0);
    }

    let base_step = depth_ext / 76.0;
    let jitter = gradient_noise(pixel + vec2f(7.0, 13.0));
    var t = t_enter + jitter * base_step;

    let warmth = p[0].y;
    let softness = p[2].w;
    let body = p[9].w;
    let extinction = 68.0 * (0.28 + 0.96 * body);

    let key_dir = p[9].xyz;
    let sky_dir = p[10].xyz;
    let cos_key = dot(key_dir, ray_dir);
    let cos_sky = dot(sky_dir, ray_dir);
    let phase_key = mix(0.88, 0.66 * hg_phase(cos_key, 0.46) + 0.34 * hg_phase(cos_key, -0.22), 0.62);
    let phase_sky = mix(0.92, hg_phase(cos_sky, 0.24), 0.38);

    let candle_warm = mix(vec3f(0.76, 0.88, 1.04), vec3f(1.28, 0.86, 0.50), warmth);
    let sky_cool = mix(vec3f(0.58, 0.76, 0.98), vec3f(0.96, 0.85, 0.72), warmth * 0.70);
    let tyndall_tint = mix(vec3f(0.62, 0.80, 1.04), vec3f(1.02, 0.88, 0.72), warmth * 0.75);
    let pearl_core = mix(vec3f(0.74, 0.84, 0.96), vec3f(1.04, 0.90, 0.76), warmth);

    var trans = 1.0;
    var accum = vec3f(0.0);
    var fresh_acc = 0.0;
    var weight_acc = 0.0;
    var skipping = false;

    for (var iter = 0; iter < 108; iter++) {
        if t >= t_exit || trans < 0.014 {
            break;
        }
        var pos = eye + ray_dir * t;
        var uvw = vec3f(pos.x / aspect + 0.5, pos.y, pos.z / depth_ext + 0.5);
        var tc = tex_uvw3(uvw);
        let coarse = textureSampleLevel(dye_mip2, linear_sampler, tc, 0.0).x;
        if coarse < 0.00022 {
            skipping = true;
            t += base_step * 2.5;
            continue;
        }
        if skipping {
            skipping = false;
            t = max(t - base_step * 1.5, t_enter);
            pos = eye + ray_dir * t;
            uvw = vec3f(pos.x / aspect + 0.5, pos.y, pos.z / depth_ext + 0.5);
            tc = tex_uvw3(uvw);
        }

        let base_soft = pow(softness, 1.35) * 1.05;
        let defocus = max(abs(uvw.z - 0.50) - 0.15, 0.0);
        let dof_lod = clamp(base_soft + defocus * (0.85 + softness * 1.45), 0.0, 1.35);
        let smoke = sample_dof_smoke(tc, dof_lod);
        let stem_taper = mix(0.72, 1.0, smoothstep(p[0].w, p[0].w + 0.13, uvw.y));
        let upper = smoothstep(p[0].w + 0.16, p[0].w + 0.54, uvw.y);
        let raw_s = max(smoke.x, 0.0);
        let lifted_s = mix(raw_s, pow(raw_s, 0.86) * 0.84, upper * 0.65);
        let sigma = lifted_s * stem_taper * mix(1.0, p[2].z * 1.58, upper);
        if sigma > 0.00015 {
            let light_s = textureSampleLevel(light_tex, linear_sampler, tc, 0.0);
            let t_key = light_s.x;
            let t_sky = light_s.y;
            let ms = light_s.z;

            let key_lit = 0.74 * t_key + 0.26 * pow(max(t_key, 0.001), 0.44);
            let sky_lit = 0.58 * t_sky + 0.42 * pow(max(t_sky, 0.001), 0.38);
            let crease = clamp((sigma - ms * 0.80) * 1.8, 0.0, 0.34);
            let rim = 1.0 + (0.24 * exp(-sigma * 3.2) + crease) * t_key;
            let direct = candle_warm * (key_lit * phase_key * 0.78 * rim)
                + sky_cool * (sky_lit * phase_sky * 0.42);
            let multi = pearl_core * (0.11 + 0.22 * clamp(ms * 2.8, 0.0, 1.0));
            let thinness = exp(-sigma * 3.2 - ms * 2.4);
            let local_rad = clamp(
                mix(direct + multi, tyndall_tint * (0.58 * key_lit + 0.50 * sky_lit), thinness * 0.52),
                vec3f(0.0),
                vec3f(1.12),
            );

            let step_tau = sigma * extinction * base_step;
            let step_tr = exp(-step_tau);
            let w = trans * (1.0 - step_tr);
            accum += w * local_rad;
            let fresh_local = clamp(smoke.z / max(smoke.y, 0.0005), 0.0, 1.0);
            fresh_acc += w * fresh_local;
            weight_acc += w;
            trans *= step_tr;
        }
        t += base_step;
    }
    let avg_fresh = select(0.0, fresh_acc / weight_acc, weight_acc > 0.0001);
    return RayResult(accum, trans, avg_fresh);
}

@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    let uv = vertex.uv;
    let debug = p[0].z;
    let res = march_plume(uv, vertex.position.xy);
    let raw_alpha = 1.0 - res.transmittance;

    if debug > 2.5 && debug < 3.5 {
        return surface_color(vec3f(res.freshness * clamp(raw_alpha * 2.0, 0.0, 1.0)), 1.0);
    }
    if debug > 0.5 && debug < 1.5 {
        return surface_color(vec3f(clamp(raw_alpha * 1.15, 0.0, 1.0)), 1.0);
    }

    let alpha = clamp(raw_alpha * p[0].x, 0.0, 0.84);
    if debug > 1.5 {
        return surface_color(vec3f(alpha), 1.0);
    }

    let smoke_tint = select(
        mix(vec3f(0.77, 0.84, 0.88), vec3f(1.0, 0.91, 0.80), p[0].y),
        clamp(res.scattered / max(raw_alpha, 0.0001), vec3f(0.0), vec3f(1.05)),
        raw_alpha > 0.0002,
    );

    if p[4].w >= 2.5 {
        return surface_color(smoke_tint * alpha, alpha);
    }
    if p[4].w >= 1.5 {
        return surface_color(smoke_tint, alpha);
    }

    let coords = clamp(vec2i(vertex.position.xy), vec2i(0), vec2i(textureDimensions(backdrop_tex)) - vec2i(1));
    let room = select(textureLoad(backdrop_tex, coords, 0).rgb, vec3f(0.0), p[4].w >= 0.5);
    var color = mix(room, smoke_tint, alpha);

    if p[5].z > 0.01 && p[4].w < 0.5 {
        let radius = max(p[5].w, 1.0);
        let bar = smoothstep(0.5, -0.5, rounded_box(vertex.position.xy, p[6], radius));
        let panel = smoothstep(0.5, -0.5, rounded_box(vertex.position.xy, p[7], radius));
        let mask = p[5].z * max(bar, panel);
        if mask > 0.001 {
            let lod = select(3.5, 4.0, panel > bar);
            let coarse_mid = textureSampleLevel(dye_mip2, linear_sampler, tex_uvw3(vec3f(uv, 0.50)), 0.0).x;
            let soft_alpha = clamp((1.0 - exp(-coarse_mid * 4.5)) * p[0].x, 0.0, 0.56);
            let blurred = mix(blurred_room(uv, lod), smoke_tint, soft_alpha);
            let luma = dot(blurred, vec3f(0.299, 0.587, 0.114));
            color = mix(color, mix(vec3f(luma), blurred, 0.76), mask);
        }
    }

    color += vec3f(quantization_offset(vertex.position.xy));
    return surface_color(clamp(color, vec3f(0.0), vec3f(1.0)), 1.0);
}
