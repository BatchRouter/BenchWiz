out vec2 screen;

void main() {
    vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2) * 2.0 - 1.0;
    screen = p * vec2(16.0 / 9.0, 1.0);
    gl_Position = vec4(p, 0, 1);
}
