out vec3 world;
flat out vec3 eye;
flat out vec3 normal;
flat out vec3 mineral;
out float seam;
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
    float radial = length(grid - vec2(15.0*cos(t), 11.0*sin(t)));
    float pulse = sin(0.30 * radial - t * 3.2);
    float wave = sin(0.126 * grid.x + 0.086 * grid.y + 1.4 * t);
    float height = 4.7 + 1.4 * pulse + 1.8 * wave + 1.1 * seed;
    height += pow(max(pulse,0.0), 8.0) * (1.0 + 2.4 * seed);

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
    seam = 0.0;
    if (face == 1) {
        y = height - (upper ? 0.0 : 0.23);
        if (upper) radius = 0.80;
        normal = normalize(vec3(n.x, 0.58, n.y));
        seam = 1.0;
    } else if (face == 2) {
        radius = k == 2 ? 0.0 : 0.80;
        y = height;
        normal = vec3(0, 1, 0);
        seam = radius;
    }
    world = vec3(grid.x + rim.x * radius, y, grid.y + rim.y * radius);
    float vein = smoothstep(0.64, 0.98, pulse) * (0.25 + 0.75 * seed);
    mineral = mix(vec3(0.009,0.21,0.16), vec3(0.21,0.98,0.50), 0.48 * seed);
    mineral = mix(mineral, vec3(1.0,0.53,0.076), vein);
    eye = vec3(sin(0.32*t) * 32.0, 34.0 + 2.0 * sin(t*0.68), -cos(0.32*t)*32.0);
    vec3 view = (world - eye) * camera(vec3(0,4,0) - eye);
    depth = view.z;
    gl_Position = vec4(view.xy * vec2(9.0/16.0,1.0) * 1.92, view.z*1.001 - 0.2, view.z);
}
