in vec2 screen;
out vec4 color;

const vec3 sun = vec3(0.145, 0.118, 0.982);
const vec3 amber = vec3(1.0, 0.31, 0.065);
const vec3 haze = vec3(0.57, 0.16, 0.17);

float channel(float z) {
    return 2.4 * sin(z * 0.16) + 1.5 * sin(z * 0.36);
}

float terrain(vec2 p) {
    float shore = smoothstep(0.92, 8.5, abs(p.x - channel(p.y)));
    if (shore <= 0.0) return -0.87;
    float rock = fbm(p * 0.33);
    return shore * (1.1 + 6.4 * rock * rock + 1.55 * noise(p * 0.14)) - 0.87;
}

// A conservative step near the shore prevents the water plane from clipping
// through the rock. Refine both primary and reflected crossings by bisection.
float trace(vec3 eye, vec3 ray, float limit, bool reflected) {
    float lo = 0.0;
    float d = 0.035;
    float horizontal = max(0.1, length(ray.xz));
    for (int i = 0; i < 104; ++i) {
        vec3 p = eye + ray * d;
        if (p.y > 9.5 || d > limit) break;
        float gap = p.y - terrain(p.xz);
        if (gap <= 0.0) {
            for (int j = 0; j < 5; ++j) {
                float m = (lo + d) * 0.5;
                vec3 q = eye + ray * m;
                if (q.y < terrain(q.xz)) d = m;
                else lo = m;
            }
            return d;
        }
        lo = d;
        // Primary rays share horizontal sample positions at each elevation.
        // Using the height gap here would skip different peaks from row to
        // row and cut sky-colored holes into distant silhouettes.
        float stepSize = 0.062 / horizontal + 0.039 * d;
        d += reflected ? max(stepSize, gap * 0.26) : stepSize;
    }
    return limit;
}

vec3 sky(vec3 ray) {
    float d = length(ray - sun);
    vec3 c = mix(haze, vec3(0.056, 0.022, 0.19), smoothstep(0.0, 0.51, ray.y));
    vec2 uv = ray.xz / (0.092 + abs(ray.y));
    float layer = fbm(uv * vec2(0.95, 2.6) + vec2(t*0.075, 0));
    float cloud = smoothstep(0.35, 0.71, layer + 0.22 * fbm(uv * 4.5 - t * 0.06));
    c = mix(c, mix(vec3(1.0, 0.27, 0.125), vec3(0.14, 0.047, 0.17), layer),
            cloud * smoothstep(0.0, 0.29, ray.y));
    c += amber * (0.084 / (d + 0.029) + 0.49 * exp(-8.0 * d));
    c += vec3(6.0, 3.9, 1.14) * (1.0 - smoothstep(0.068, 0.0695, d));
    return c;
}

vec3 mist(vec3 ray) {
    return haze + amber * pow(max(dot(sun, ray), 0.0), 22.0);
}

vec3 cliff(vec3 p, vec3 ray, float dist) {
    float e = 0.007 + dist * 0.001;
    vec3 n = normalize(vec3(terrain(p.xz - vec2(e, 0)) - terrain(p.xz + vec2(e, 0)), 2.0 * e,
                            terrain(p.xz - vec2(0, e)) - terrain(p.xz + vec2(0, e))));
    float basalt = fbm(p.xz * 4.0 + p.y);
    float light = max(dot(n, sun), 0.0);
    float shadow = 1.0;
    float stepSize = 0.09;
    for (int i = 0; i < 10; ++i) {
        vec3 probe = p + n * 0.035 + sun * stepSize;
        shadow = min(shadow, clamp(5.5 * (probe.y - terrain(probe.xz)) / stepSize, 0.0, 1.0));
        stepSize *= 1.68;
    }
    vec3 c = vec3(0.028, 0.017, 0.060) * (0.37 + basalt + 0.45*n.y);
    c += amber * (0.16 + basalt * 0.77) * light * (0.18 + 0.82 * shadow);
    c += vec3(0.084,0.048,0.11) * pow(1.0 - clamp(dot(-ray,n), 0.0, 1.0), 4.0);
    float cracks = abs(noise(p.xz * 2.7 + basalt) - 0.5);
    float lava = (exp(-cracks * 58.0) + 0.085 * exp(-cracks * 8.0)) * smoothstep(0.47, 0.74, basalt);
    c += vec3(5.1, 0.45, 0.016) * lava * (0.82 + 0.18 * sin(t*4.0 + p.z));
    return mix(c, mist(ray), 1.0 - exp(-dist * 0.040));
}

float ripple(vec2 p) {
    p.x *= 0.36;
    return fbm(p + vec2(t * 0.34, t * 0.82)) + 0.29 * noise(4.0 * p - t);
}

vec3 ocean(vec3 p, vec3 ray, float dist) {
    vec2 uv = p.xz * 2.4;
    float h = ripple(uv);
    vec3 n = normalize(vec3(h - ripple(uv + vec2(0.03,0)), 0.22 + dist * 0.008,
                            h - ripple(uv + vec2(0,0.03))));
    vec3 r = reflect(ray, n);
    r.y = max(0.006, r.y);
    r = normalize(r);
    float fresnel = pow(1.0 - clamp(dot(n, -ray), 0.0, 1.0), 3.5);
    float d = trace(p, r, 35.0, true);
    vec3 reflected = d < 35.0 ? cliff(p + r*d, r, d) : sky(r);
    float glint = pow(max(dot(r, sun), 0.0), 480.0);
    if (d >= 35.0) reflected += amber * glint * 2.7;
    vec3 sea = mix(vec3(0.008,0.026,0.048), reflected, 0.32 + 0.64 * fresnel);
    return mix(sea, mist(ray), 1.0 - exp(-dist * 0.037));
}

void main() {
    float z = 3.1 * t;
    vec3 eye = vec3(channel(z) * 0.74, 1.35 + 0.32 * sin(1.36*t), z);
    vec3 forward = vec3((channel(z+5.0) - eye.x) * 0.105, -0.065, 1.0);
    vec2 uv = spin(0.064 * sin(z * 0.28)) * screen;
    vec3 ray = camera(forward) * normalize(vec3(uv, 1.61));
    float water = ray.y < 0.0 ? -eye.y / ray.y : 80.0;
    float limit = min(water, 65.0);
    float dist = trace(eye, ray, limit, false);
    vec3 c;
    if (dist < limit) c = cliff(eye + dist * ray, ray, dist);
    else if (water < 65.0) c = ocean(eye + ray * water, ray, water);
    else c = sky(ray);
    float halo = exp(-12.0 * length(ray - sun));
    c += amber * (0.14 * halo + 0.034 * exp(-65.0 * abs(ray.y - sun.y)));
    color = vec4(finishColor(c, screen), 1);
}
