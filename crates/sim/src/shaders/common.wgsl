@group(0) @binding(0) var<uniform> p: array<vec4f, 16>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var nearest_sampler: sampler;
@group(0) @binding(3) var tex_a: texture_2d<f32>;
@group(0) @binding(4) var tex_b: texture_2d<f32>;
@group(0) @binding(5) var tex_c: texture_2d<f32>;
@group(0) @binding(6) var tex_d: texture_2d<f32>;

struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) index: u32) -> Vertex {
    let uv = array(vec2f(0.0, 0.0), vec2f(2.0, 0.0), vec2f(0.0, 2.0))[index];
    return Vertex(vec4f(uv * 2.0 - 1.0, 0.0, 1.0), uv);
}

// The field keeps the original y-up coordinates. Only texel addressing is y-down.
fn texture_uv(uv: vec2f) -> vec2f {
    return vec2f(uv.x, 1.0 - uv.y);
}

fn read_linear(field: texture_2d<f32>, uv: vec2f) -> vec4f {
    return textureSampleLevel(field, linear_sampler, texture_uv(uv), 0.0);
}

fn read_nearest(field: texture_2d<f32>, uv: vec2f) -> vec4f {
    return textureSampleLevel(field, nearest_sampler, texture_uv(uv), 0.0);
}

fn texel_size(field: texture_2d<f32>) -> vec2f {
    return 1.0 / vec2f(textureDimensions(field));
}

struct Stencil {
    left: vec2f,
    right: vec2f,
    top: vec2f,
    bottom: vec2f,
}

fn stencil(uv: vec2f, step: vec2f) -> Stencil {
    let dx = vec2f(step.x, 0.0);
    let dy = vec2f(0.0, step.y);
    return Stencil(uv - dx, uv + dx, uv + dy, uv - dy);
}

fn outside_view(uv: vec2f) -> bool {
    return any(uv < vec2f(0.0)) || any(uv > vec2f(1.0));
}

fn diffuse_and_cool(initial: vec4f, field: texture_2d<f32>, departure: vec2f, y: f32) -> vec4f {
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
        let taps = stencil(departure, texel_size(field) * (2.5 * scale));
        var neighborhood = read_linear(field, taps.right);
        neighborhood += read_linear(field, taps.left);
        neighborhood += read_linear(field, taps.top);
        neighborhood += read_linear(field, taps.bottom);
        let weight = clamp(diffusion * maturity * dt, 0.0, 0.12);
        transported = mix(transported, neighborhood * 0.25, weight);
    }
    let top_loss = top_outflow * smoothstep(0.88, 1.0, y);
    transported /= 1.0 + (dissipation + top_loss) * dt;
    transported.b /= 1.0 + cooling * abs(dt);
    return transported;
}
