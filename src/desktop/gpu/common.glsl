uniform float t;

float hash(vec2 p) {
    vec3 q = fract(p.xyx * vec3(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1,0)), f.x),
               mix(hash(i + vec2(0,1)), hash(i + vec2(1,1)), f.x), f.y);
}

float fbm(vec2 p) {
    float sum = 0.0;
    float gain = 0.52;
    for (int i = 0; i < 5; ++i) {
        sum += gain * noise(p);
        p = mat2(1.6, 1.2, -1.2, 1.6) * p + 7.5;
        gain *= 0.5;
    }
    return sum;
}

mat2 spin(float a) {
    return mat2(cos(a), sin(a), -sin(a), cos(a));
}

// Camera looks down its positive Z axis. Screen space spans ±1 vertically.
mat3 camera(vec3 forward) {
    vec3 z = normalize(forward);
    vec3 x = normalize(cross(vec3(0,1,0), z));
    return mat3(x, cross(z, x), z);
}

vec3 finishColor(vec3 light, vec2 screen) {
    light = max(vec3(0), light) * (1.0 - 0.085 * dot(screen, screen));
    vec3 film = light * (2.51 * light + 0.03) / (light * (2.43 * light + 0.59) + 0.14);
    return pow(clamp(film, 0.0, 1.0), vec3(0.4545));
}
