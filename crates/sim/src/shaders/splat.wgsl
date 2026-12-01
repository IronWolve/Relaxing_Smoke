@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    var displacement = vertex.uv - p[0].zw;
    displacement.x *= p[0].x;
    displacement *= p[1].xy;
    let gaussian = exp(-dot(displacement, displacement) / p[0].y);
    let added = gaussian * p[2].rgb;
    return vec4f(read_linear(tex_a, vertex.uv).rgb + added, 1.0);
}
