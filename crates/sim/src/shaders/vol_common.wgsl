@group(0) @binding(0) var<uniform> p: array<vec4f, 16>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var nearest_sampler: sampler;
@group(0) @binding(3) var tex_a: texture_3d<f32>;
@group(0) @binding(4) var tex_b: texture_3d<f32>;
@group(0) @binding(5) var tex_c: texture_3d<f32>;
@group(0) @binding(6) var tex_d: texture_3d<f32>;
@group(0) @binding(7) var out_tex: texture_storage_3d<rgba16float, write>;

// Keep y-up world coordinates; 3D texture row 0 is at the top of the volume.
fn tex_uvw(uvw: vec3f) -> vec3f {
    return vec3f(uvw.x, 1.0 - uvw.y, uvw.z);
}

fn voxel_uvw(gid: vec3u, dims: vec3u) -> vec3f {
    let tc = (vec3f(gid) + 0.5) / vec3f(dims);
    return vec3f(tc.x, 1.0 - tc.y, tc.z);
}

fn read_linear3(field: texture_3d<f32>, uvw: vec3f) -> vec4f {
    return textureSampleLevel(field, linear_sampler, tex_uvw(uvw), 0.0);
}

fn read_nearest3(field: texture_3d<f32>, uvw: vec3f) -> vec4f {
    return textureSampleLevel(field, nearest_sampler, tex_uvw(uvw), 0.0);
}

fn texel_size3(field: texture_3d<f32>) -> vec3f {
    return 1.0 / vec3f(textureDimensions(field));
}

fn outside_volume(uvw: vec3f) -> bool {
    return uvw.x < 0.0 || uvw.x > 1.0 || uvw.y < 0.0 || uvw.y > 1.0;
}

struct Stencil3 {
    left: vec3f,
    right: vec3f,
    top: vec3f,
    bottom: vec3f,
    front: vec3f,
    back: vec3f,
}

fn stencil3(uvw: vec3f, step: vec3f) -> Stencil3 {
    let dx = vec3f(step.x, 0.0, 0.0);
    let dy = vec3f(0.0, step.y, 0.0);
    let dz = vec3f(0.0, 0.0, step.z);
    return Stencil3(uvw - dx, uvw + dx, uvw + dy, uvw - dy, uvw - dz, uvw + dz);
}

fn diffuse_and_cool3(initial: vec4f, field: texture_3d<f32>, departure: vec3f, y: f32) -> vec4f {
    let dt = p[0].x;
    let dissipation = p[0].y;
    let diffusion = p[0].z;
    let top_outflow = p[0].w;
    let source_y = p[1].x;
    let cooling = p[1].w;
    var transported = initial;
    let height_maturity = smoothstep(source_y + 0.02, source_y + 0.24, y);
    var maturity = height_maturity;
    if p[2].y > 0.0 {
        let presence = smoothstep(0.002, 0.075, initial.r);
        let freshness = clamp(initial.b / max(initial.r, 0.0005), 0.0, 1.0);
        let carried = smoothstep(0.06, 0.52, 1.0 - freshness);
        maturity = mix(height_maturity, max(height_maturity, carried), p[2].y * presence);
    }
    if diffusion > 0.0 && maturity > 0.0 {
        let scale = select(1.0, p[2].z, p[2].z > 0.0);
        let taps = stencil3(departure, texel_size3(field) * (1.4 * scale));
        var neighborhood = read_linear3(field, taps.right) + read_linear3(field, taps.left);
        neighborhood += read_linear3(field, taps.top) + read_linear3(field, taps.bottom);
        neighborhood += read_linear3(field, taps.back) + read_linear3(field, taps.front);
        let weight = clamp(diffusion * maturity * abs(dt) * 0.22, 0.0, 0.032);
        transported = mix(transported, neighborhood * (1.0 / 6.0), weight);
    }
    let top_loss = top_outflow * smoothstep(0.91, 1.0, y);
    transported /= 1.0 + (dissipation * 0.72 + top_loss) * abs(dt);
    transported.b /= 1.0 + cooling * abs(dt);
    return transported;
}
