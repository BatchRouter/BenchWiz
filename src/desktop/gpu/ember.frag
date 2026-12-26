in vec2 screen;
out vec4 color;

const vec3 sun = vec3(0.176, 0.091, 0.980);
const vec3 amber = vec3(1.0, 0.32, 0.076);
const vec3 haze = vec3(0.69, 0.224, 0.19);

float channel(float z) {
    return 2.4 * sin(z * 0.16) + 1.5 * sin(z * 0.36);
}

// Banks drop below sea level along a winding channel.
float terrain(vec2 p) {
    float shore = smoothstep(1.0, 9.0, abs(p.x - channel(p.y)));
    float rock = fbm(p * 0.33);
    return shore * (1.0 + 5.5 * rock * rock + 1.4 * noise(p * 0.14)) - 0.87;
}

vec3 sky(vec3 ray) {
    float d = length(ray - sun);
    vec3 c = mix(haze, vec3(0.067, 0.036, 0.20), smoothstep(0.0, 0.48, ray.y));
    vec2 uv = ray.xz / (0.075 + abs(ray.y));
    float cloud = smoothstep(0.42, 0.73, fbm(uv * vec2(0.86, 2.8) + vec2(t*0.04, 0)));
    c = mix(c, vec3(0.91, 0.25, 0.18), cloud * smoothstep(0.0, 0.28, ray.y));
    c += amber * (0.095 / (d + 0.035) + 0.38 * exp(-8.0 * d));
    c += vec3(3.0, 1.83, 0.73) * (1.0 - smoothstep(0.065, 0.067, d));
    return c;
}

float ripple(vec2 p) {
    p.x *= 0.35;
    return fbm(p + vec2(t * 0.34, t * 0.8)) + 0.4 * noise(4.0 * p - t);
}

vec3 ocean(vec3 p, vec3 ray, float dist) {
    vec2 uv = p.xz * 2.2;
    float h = ripple(uv);
    vec3 n = normalize(vec3(h - ripple(uv + vec2(0.03,0)), 0.32 + dist * 0.01,
                            h - ripple(uv + vec2(0,0.03))));
    vec3 reflected = reflect(ray, n);
    float fresnel = pow(1.0 - max(0.0, dot(n, -ray)), 4.0);
    float glint = pow(max(dot(reflected, sun), 0.0), 350.0);
    vec3 sea = mix(vec3(0.008,0.033,0.06), sky(reflected), 0.15 + 0.68 * fresnel);
    return sea + amber * glint * 2.0;
}

vec3 cliff(vec3 p, vec3 ray, float dist) {
    float e = 0.007 + dist * 0.001;
    vec3 n = normalize(vec3(p.y - terrain(p.xz + vec2(e, 0)), e,
                            p.y - terrain(p.xz + vec2(0, e))));
    float basalt = fbm(p.xz * 4.0 + p.y);
    float light = max(dot(n, sun), 0.0);
    vec3 c = vec3(0.032, 0.022, 0.063) * (0.4 + basalt);
    c += amber * (0.12 + basalt * 0.6) * light;
    float cracks = abs(noise(p.xz * 2.7 + basalt) - 0.5);
    float lava = (1.0 - smoothstep(0.015, 0.06, cracks)) * smoothstep(0.50, 0.72, basalt);
    return c + vec3(3.0, 0.25, 0.012) * lava * (0.8 + 0.2 * sin(t*4.0 + p.z));
}

void main() {
    float z = 2.5 * t;
    vec3 eye = vec3(channel(z) * 0.68, 1.25 + 0.23 * sin(1.3*t), z);
    vec3 forward = vec3((channel(z+5.0) - eye.x) * 0.11, -0.085, 1.0);
    vec2 uv = spin(0.043 * sin(z * 0.28)) * screen;
    vec3 ray = camera(forward) * normalize(vec3(uv, 1.66));
    float water = ray.y < 0.0 ? -eye.y / ray.y : 80.0;
    float limit = min(water, 65.0);
    float dist = 0.0;
    vec3 c = sky(ray);
    for (int i=0; i<100; ++i) {
        vec3 p = eye + dist * ray;
        float gap = p.y - terrain(p.xz);
        if (gap < 0.003 + dist * 0.0007) {
            c = cliff(p, ray, dist);
            break;
        }
        dist += max(0.018, gap * 0.25);
        if (dist >= limit) {
            dist = limit;
            if (water < 65.0) c = ocean(eye + ray * water, ray, water);
            break;
        }
    }
    float fog = 1.0 - exp(-dist * 0.043);
    vec3 mist = haze + amber * pow(max(dot(sun, ray), 0.0), 22.0);
    c = mix(c, mist, fog * (1.0 - smoothstep(0.0, 0.13, ray.y)));
    color = vec4(finishColor(c, screen), 1);
}
