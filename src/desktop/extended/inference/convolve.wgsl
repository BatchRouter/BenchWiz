// Channels are packed four at a time. Every invocation computes four output
// features at one pixel in one image. Weights are [y, x, input, output].
@group(0) @binding(0) var<storage, read> source: array<vec4f>;
@group(0) @binding(1) var<storage, read> weights: array<vec4f>;
@group(0) @binding(2) var<storage, read_write> destination: array<vec4f>;
@group(0) @binding(3) var<uniform> shape: vec4u;

@compute @workgroup_size(8, 8)
fn convolve(@builtin(global_invocation_id) id: vec3u) {
    let width = shape.x;
    let inputs = shape.y;
    let outputs = shape.z;
    let side = width - 2u;
    if (id.x >= side || id.y >= side) { return; }
    let image = id.z / outputs;
    let feature = id.z % outputs;
    var sum = vec4f(0.0);
    for (var y = 0u; y < 3u; y++) {
        for (var x = 0u; x < 3u; x++) {
            let pixel = ((image * width + id.y + y) * width + id.x + x) * inputs;
            for (var group = 0u; group < inputs; group++) {
                let v = source[pixel + group];
                let base = ((y * 3u + x) * inputs + group) * 4u * outputs + feature;
                sum += v.x * weights[base];
                sum += v.y * weights[base + outputs];
                sum += v.z * weights[base + 2u * outputs];
                sum += v.w * weights[base + 3u * outputs];
            }
        }
    }
    let pixel = (image * side + id.y) * side + id.x;
    destination[pixel * outputs + feature] = select(sum, max(sum, vec4f(0.0)), shape.w != 0u);
}
