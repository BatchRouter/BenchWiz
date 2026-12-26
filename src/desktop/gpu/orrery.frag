in vec2 screen;
out vec4 color;

const vec3 ion = vec3(0.06, 0.88, 1.0);
const vec3 violet = vec3(0.60, 0.097, 1.0);
const vec3 gold = vec3(1.0, 0.37, 0.064);

vec3 cosmos(vec3 d) {
    vec2 uv = d.xy / (0.25 + abs(d.z));
    float nebula = fbm(uv * 2.4 + t * 0.03);
    float dust = fbm(uv * 6.0 - nebula * 3.0);
    float arc = exp(-3.0 * abs(uv.y - 0.52 * uv.x + nebula - 0.5));
    vec3 sky = vec3(0.002, 0.004, 0.016);
    sky += mix(violet, ion, smoothstep(-0.2, 0.53, uv.x)) * nebula * dust * arc * 0.65;
    vec2 cell = uv * 86.0;
    float star = hash(floor(cell));
    vec2 offset = fract(cell) - vec2(fract(star * 124.3), fract(star * 109.7));
    sky += vec3(1.2) * step(0.948, star) * exp(-180.0 * dot(offset, offset));
    // Broad strips of light reflected in the polished metal.
    sky += 1.4 * ion * smoothstep(0.92, 0.99, abs(d.y));
    sky += 1.2 * violet * smoothstep(0.91, 0.99, abs(d.x));
    return sky;
}

vec3 orbit(vec3 p, float i) {
    p.xy = spin(i * 1.84 + t * 0.28) * p.xy;
    p.yz = spin(0.48 + 0.39 * sin(t * 0.73 + i * 1.63)) * p.yz;
    p.xz = spin((t * 0.93 + i * 2.7) * (1.0 + 0.27 * i)) * p.xz;
    return p;
}

// Distance, material index, distance to the nearest emissive object.
vec3 field(vec3 p) {
    float r = length(p);
    vec3 hit = vec3(r - 0.73, 0, abs(r - 0.73) + 0.14);
    for (int i=0; i<3; ++i) {
        float layer = float(i);
        vec3 local = orbit(p, layer);
        float radius = 1.06 + layer * 0.37;
        float ring = length(vec2(length(local.xz) - radius, local.y));
        float moon = length(local - vec3(radius, 0, 0)) - 0.144;
        if (ring - 0.041 < hit.x) hit.xy = vec2(ring - 0.041, 1.0 + layer);
        if (moon < hit.x) hit.xy = vec2(moon, 4.0 + layer);
        hit.z = min(hit.z, min(ring, abs(moon) + 0.055));
    }
    return hit;
}

vec3 normalAt(vec3 p) {
    const vec2 e = vec2(0.001, -0.001);
    return normalize(e.xyy * field(p + e.xyy).x + e.yyx * field(p + e.yyx).x
                   + e.yxy * field(p + e.yxy).x + e.xxx * field(p + e.xxx).x);
}

vec3 metal(vec3 p, vec3 ray, vec3 n, float id) {
    vec3 accent = id == 1.0 || id == 4.0 ? ion : (id == 2.0 || id == 5.0 ? violet : gold);
    float rim = pow(1.0 - clamp(dot(-ray, n), 0.0, 1.0), 3.0);
    float diffuse = max(dot(n, normalize(vec3(0.7,1,-0.5))), 0.0);
    vec3 c = vec3(0.022,0.023,0.055) * (0.36 + diffuse);
    c += accent * (rim * 0.62 + 0.12 * diffuse);
    if (id == 0.0) {
        p.xz = spin(t * 0.59) * p.xz;
        p.xy = spin(t * 0.42) * p.xy;
        float bands = sin(p.y * 22.0 + 1.8 * sin(5.0 * p.z));
        float pattern = smoothstep(0.66, 0.96, bands);
        c = mix(c, vec3(0.006,0.05,0.065), pattern);
        c += ion * (smoothstep(0.96, 1.0, bands) + 1.8 * rim);
    } else if (id <= 3.0) {
        vec3 q = orbit(p, id - 1.0);
        float angle = atan(q.z, q.x);
        float dash = smoothstep(-0.67, -0.57, sin(angle * 19.0));
        c += accent * (0.16 + 2.4 * dash) * (1.0 - smoothstep(0.009, 0.016, abs(q.y)));
    } else {
        c += accent * (0.48 + 2.6 * rim + 0.42 * diffuse);
    }
    return c;
}

void main() {
    vec3 eye = vec3(0.0, 0.23 * sin(0.8*t), -4.85 + 0.18 * cos(0.9*t));
    vec3 ray = camera(-eye) * normalize(vec3(screen, 2.0));
    vec3 c = vec3(0);
    float energy = 1.0;
    for (int bounce = 0; bounce < 2; ++bounce) {
        float d = max(0.0, length(eye) - 2.0);
        float glow = 0.0;
        vec3 hit = vec3(1);
        for (int i=0; i<78; ++i) {
            hit = field(eye + ray*d);
            glow += exp(-hit.z*15.0) * min(0.05, hit.x);
            if (hit.x < 0.001 || d > 8.0) break;
            d += hit.x;
        }
        c += energy * glow * mix(violet, ion, smoothstep(-0.6,0.6,ray.x)) * 1.4;
        if (hit.x >= 0.001) {
            c += energy * cosmos(ray);
            break;
        }
        vec3 p = eye + ray*d;
        vec3 n = normalAt(p);
        c += energy * metal(p, ray, n, hit.y);
        energy *= hit.y == 0.0 ? 0.72 : 0.45;
        ray = reflect(ray, n);
        eye = p + n * 0.004;
        if (bounce == 1) c += energy * cosmos(ray);
    }
    color = vec4(finishColor(c, screen), 1);
}
