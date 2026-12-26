in vec3 world;
flat in vec3 eye;
flat in vec3 normal;
flat in vec3 mineral;
in float seam;
in float depth;
out vec4 color;

vec3 pointLight(vec3 pos, vec3 tint, vec3 view) {
    vec3 delta = pos - world;
    vec3 l = normalize(delta);
    float diffuse = max(dot(normal, l), 0.0);
    float specular = pow(max(dot(normal, normalize(l + view)), 0.0), 24.0);
    return tint * (diffuse * mineral + 1.5 * specular) / (1.0 + 0.0025 * dot(delta, delta));
}

void main() {
    vec3 view = normalize(eye - world);
    vec3 c = mineral * (0.062 + 0.14 * max(normal.y,0.0));
    c += pointLight(vec3(17.0*cos(t), 24, 21.0*sin(t)), vec3(0.9,1.3,1.2), view);
    c += pointLight(vec3(30.0*sin(t), 17, -25.0*cos(t)), vec3(2.1,1.44,0.35), view);
    c += pointLight(vec3(-21, 12, 19.0*sin(1.7*t)), vec3(0.2,0.87,1.1), view);
    c += mineral * 0.43 * smoothstep(0.61, 0.84, seam);
    c *= smoothstep(-1.0, 7.0, world.y);
    float fog = smoothstep(49.0, 117.0, depth);
    c = mix(c, vec3(0.008,0.060,0.068), fog);
    vec2 screen = (gl_FragCoord.xy - vec2(640, 360)) / 360.0;
    color = vec4(finishColor(c, screen), 1);
}
