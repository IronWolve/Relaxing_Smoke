@fragment
fn fs(vertex: Vertex) -> @location(0) vec4f {
    return read_nearest(tex_a, vertex.uv) * p[0].x;
}
