// Each group shares one 128-body tile at a time. Every thread accumulates
// acceleration on its own body, including a zero self-force with softening.
@group(0) @binding(0) var<storage, read> bodies: array<vec4f>;
@group(0) @binding(1) var<storage, read_write> forces: array<vec4f>;
var<workgroup> tile: array<vec4f, 128>;

@compute @workgroup_size(128)
fn gravity(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) lane: u32) {
    let center = bodies[id.x].xyz;
    var acceleration = vec3f(0.0);
    for (var base = 0u; base < arrayLength(&bodies); base += 128u) {
        tile[lane] = bodies[base + lane];
        workgroupBarrier();
        for (var i = 0u; i < 128u; i++) {
            let displacement = tile[i].xyz - center;
            let inverse_r = inverseSqrt(dot(displacement, displacement) + 0.015625);
            acceleration += displacement * (tile[i].w * inverse_r * inverse_r * inverse_r);
        }
        workgroupBarrier();
    }
    forces[id.x] = vec4f(acceleration, 1.0);
}
