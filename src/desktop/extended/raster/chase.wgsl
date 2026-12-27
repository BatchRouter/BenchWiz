@group(0) @binding(0) var<storage, read> links: array<u32>;
@group(0) @binding(1) var<storage, read_write> cursor: array<u32>;

@compute @workgroup_size(1)
fn chase() {
    // A single invocation deliberately exposes load-to-use latency.
    let first = cursor[0];
    var next = first;
    for (var i = 0u; i < 16384u; i++) {
        next = links[next];
    }
    cursor[0] = next;
    cursor[1] = first;
}
