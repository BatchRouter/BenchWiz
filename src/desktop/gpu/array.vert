out vec3 world;
flat out vec3 eye;
flat out vec3 normal;
flat out vec3 mineral;
flat out float crown;
out vec2 local;
out vec2 projected;

out float depth;

// A six-sided pillar with beveled shoulders and an inset crown.
// Each instance has 6 × (2 wall + 2 bevel + 1 cap) triangles.
vec2 corner(int side) {
    float a = 1.04719755 * float(side);
    return vec2(cos(a), sin(a));
}

void main() {
    int row = gl_InstanceID / 320;
    int col = gl_InstanceID % 320;
    vec2 grid = vec2(float(col - 160) * 1.5, (float(row - 120) + 0.5 * float(col % 2)) * 1.73205);
    float seed = hash(grid);
    vec2 focus = vec2(12.0*cos(t), 9.0*sin(t));
    float radial = length(grid - focus);
    float pulse = sin(0.38 * radial - t * 5.2);
    float crosswave = sin(0.23 * length(grid + focus) + t * 3.4);
    float wave = sin(0.126 * grid.x + 0.086 * grid.y + 1.4 * t);
    float height = 5.6 + 1.9 * pulse + 1.8 * wave + 0.9 * crosswave + 1.2 * seed;
    height += pow(max(pulse,0.0), 8.0) * (1.0 + 4.7 * seed);
    crown = height;

    int side = gl_VertexID / 15;
    int face = (gl_VertexID % 15) / 6;
    int k = gl_VertexID % 15 - face * 6;
    vec2 a = corner(side);
    vec2 b = corner(side + 1);
    vec2 rim = (k == 1 || k == 4 || k == 5) ? b : a;
    bool upper = k == 2 || k == 3 || k == 5;
    float radius = 0.953;
    float y = upper ? height - 0.23 : -2.0;
    vec2 n = normalize(a + b);
    normal = vec3(n.x, 0, n.y);

    if (face == 1) {
        y = height - (upper ? 0.0 : 0.23);
        if (upper) radius = 0.80;
        normal = normalize(vec3(n.x, 0.58, n.y));

    } else if (face == 2) {
        radius = k == 2 ? 0.0 : 0.80;
        y = height;
        normal = vec3(0, 1, 0);

    }
    local = rim * radius;
    world = vec3(grid.x + rim.x * radius, y, grid.y + rim.y * radius);
    float vein = smoothstep(0.64, 0.98, pulse) * (0.25 + 0.75 * seed);
    mineral = mix(vec3(0.004,0.065,0.079), vec3(0.038,0.47,0.24), seed * 0.72);
    mineral = mix(mineral, vec3(1.0,0.41,0.032), vein);
    float angle = 0.51*t + 0.17*sin(1.2*t);
    float climb = 0.5 + 0.5*cos(0.83*t);
    eye = vec3(sin(angle) * 28.0, 29.0 + 15.0 * climb, -cos(angle)*28.0);
    vec3 view = (world - eye) * camera(vec3(0,4,0) - eye);
    depth = view.z;
    projected = view.xy * 1.92;
    gl_Position = vec4(view.xy * vec2(9.0/16.0,1.0) * 1.92, view.z*1.001 - 0.2, view.z);
}
