@group(0) @binding(0) var<storage, read> source: array<vec4u>;
@group(0) @binding(1) var<storage, read_write> destination: array<vec4u>;

@compute @workgroup_size(256)
fn stream(@builtin(global_invocation_id) id: vec3u) {
    let value = source[id.x];
    // Transform every word. The next iteration consumes this output.
    destination[id.x] = (value << vec4u(1u) | value >> vec4u(31u)) ^ vec4u(0x9e3779b9u);
}
