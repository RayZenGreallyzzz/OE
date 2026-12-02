// Reference row-major matrix multiply. One invocation per output element.
struct Shape {
    m: u32,
    k: u32,
    n: u32,
    pad: u32,
}
@group(0) @binding(0) var<storage, read> a: array<f32>;
@group(0) @binding(1) var<storage, read> b: array<f32>;
@group(0) @binding(2) var<storage, read_write> c: array<f32>;
@group(0) @binding(3) var<uniform> shape: Shape;

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let col = id.x;
    let row = id.y;
    if (row >= shape.m || col >= shape.n) { return; }
    var sum = 0.0;
    for (var p = 0u; p < shape.k; p = p + 1u) {
        sum = sum + a[row * shape.k + p] * b[p * shape.n + col];
    }
    c[row * shape.n + col] = sum;
}
