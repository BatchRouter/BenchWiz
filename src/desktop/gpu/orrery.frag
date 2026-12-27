in vec2 screen;
out vec4 color;

const vec3 ion = vec3(0.028, 0.79, 1.0);
const vec3 violet = vec3(0.51, 0.061, 1.0);
const vec3 gold = vec3(1.0, 0.32, 0.033);

#ifdef EXTREME
const int bounces = 4;
#else
const int bounces = 3;
#endif

vec3 stars(vec2 p, float scale, float threshold) {
    vec2 cell = p * scale;
    float seed = hash(floor(cell));
    vec2 delta = fract(cell) - vec2(fract(seed * 124.3), fract(seed * 109.7));
    float glow = exp(-148.0 * dot(delta,delta)) + 0.08 * exp(-15.0 * length(delta));
    float twinkle = 0.78 + 0.22 * sin(65.0 * seed + 2.7 * t);
    return mix(vec3(0.38,0.70,1.0), vec3(1.0,0.66,0.49), fract(seed * 47.0))
        * glow * step(threshold, seed) * twinkle;
}

vec3 cosmos(vec3 d) {
    vec2 uv = d.xy / (0.25 + abs(d.z));
    float nebula = fbm(uv * 2.4 + t * 0.028);
    float dust = fbm(uv * 7.0 - nebula * 3.0);
    float filaments = fbm(uv * 16.0 - dust * 2.2);
    float arc = exp(-4.2 * abs(uv.y - 0.52 * uv.x + nebula - 0.5));
    vec3 sky = vec3(0.0015, 0.002, 0.013);
    vec3 gas = mix(violet, ion, smoothstep(-0.2, 0.53, uv.x));
    sky += gas * nebula * dust * arc * (0.11 + 0.91 * filaments);
    sky += 2.2 * stars(uv + t * 0.012, 53.0, 0.965) + stars(uv + t * 0.005, 106.0, 0.91);
    // Moving light bars serve as a studio environment for secondary rays.
    sky += 2.7 * ion * smoothstep(0.92, 0.99, abs(d.y));
    sky += 2.1 * violet * smoothstep(0.91, 0.99, abs(d.x));
    return sky;
}

vec3 orbit(vec3 p, float i) {
    p.xy = spin(i * 1.84 + t * 0.38) * p.xy;
    p.yz = spin(0.57 + 0.49 * sin(t * 0.79 + i * 1.63)) * p.yz;
    p.xz = spin((t * 1.44 + i * 2.7) * (1.0 + 0.27 * i)) * p.xz;
    return p;
}

vec3 tint(float id) {
    return id == 0.0 ? ion : (id == 1.0 ? violet : gold);
}

// Distance, material index, distance to the nearest emissive object.
// Each orbit has a chamfered track, a parallel filament and a pair of moons.
vec3 field(vec3 p) {
    float r = length(p);
    vec3 hit = vec3(r - 0.75, 0, abs(r - 0.75) + 0.094);
    for (int i=0; i<3; ++i) {
        float layer = float(i);
        vec3 q = orbit(p, layer);
        float radius = 1.11 + layer * 0.41;
        vec2 track = vec2(length(q.xz) - radius, q.y);
        vec2 join = abs(track) - vec2(0.018, 0.047);
        float ring = length(max(join,0.0)) + min(max(join.x,join.y),0.0) - 0.012;
        float cable = length(track - vec2(0.083, 0)) - 0.009;
#ifdef EXTREME
        // Twin helical light guides wind around the edge of each track.
        // The small angular pitch keeps the distance estimate conservative.
        float twist = 9.0 * atan(q.z, q.x) + 2.8 * t;
        vec2 winding = vec2(0.014 * cos(twist), 0.053 * sin(twist));
        vec2 guide = track - vec2(0.087, 0.0);
        cable = 0.84 * (min(length(guide - winding), length(guide + winding)) - 0.007);
#endif
        float moon = min(length(q - vec3(radius,0,0)) - 0.173, length(q + vec3(radius,0,0)) - 0.088);
        if (ring < hit.x) hit.xy = vec2(ring, 1.0 + layer);
        if (moon < hit.x) hit.xy = vec2(moon, 4.0 + layer);
        if (cable < hit.x) hit.xy = vec2(cable, 7.0 + layer);
        hit.z = min(hit.z, min(abs(cable), abs(moon) + 0.026));
    }
    return hit;
}

vec3 normalAt(vec3 p) {
    const vec2 e = vec2(0.0007, -0.0007);
    return normalize(e.xyy * field(p + e.xyy).x + e.yyx * field(p + e.yyx).x
                   + e.yxy * field(p + e.yxy).x + e.xxx * field(p + e.xxx).x);
}

vec3 core(vec3 p, float rim, float diffuse) {
    p.xz = spin(t * 0.72) * p.xz;
    p.xy = spin(t * 0.56) * p.xy;
    float azimuth = atan(p.z, p.x);
    float latitude = asin(clamp(p.y / 0.75, -1.0, 1.0));
    vec2 cell = vec2(azimuth, latitude) * vec2(3.81972, 4.45634);
    cell.x += 0.5 * mod(floor(cell.y), 2.0);
    vec2 tile = abs(fract(cell) - 0.5);
    float seam = max(tile.x, tile.y);
    float seed = hash(floor(cell));
    vec3 panel = mix(vec3(0.006,0.014,0.044), vec3(0.087,0.18,0.23), seed);
    vec3 c = panel * (0.28 + diffuse);
    c += ion * (smoothstep(0.439, 0.485, seam) * (0.16 + 1.25 * pow(seed,5.0)) + 1.9 * rim);
    float vents = smoothstep(0.4,0.46,tile.x) * (1.0 - smoothstep(0.16,0.25,tile.y));
    c += gold * 1.75 * step(0.71,seed) * vents;
    float equator = abs(p.y);
    if (equator < 0.096) {
        float plasma = fbm(vec2(azimuth * 3.5 - t, p.y * 19.0 + t));
        c = mix(ion, violet, plasma) * (1.4 + plasma);
        c *= 0.42 + 0.58 * smoothstep(0.0, 0.07, abs(sin(24.0*azimuth)));
        if (equator > 0.071) c = gold * 1.42;
    }
    return c;
}

vec3 metal(vec3 p, vec3 ray, vec3 n, float id) {
    float rim = pow(1.0 - clamp(dot(-ray, n), 0.0, 1.0), 3.0);
    vec3 source = normalize(vec3(0.7,1,-0.5));
    float diffuse = max(dot(n, source), 0.0);
    float shadow = 1.0;
    float d = 0.012;
    for (int i = 0; i < 10; ++i) {
        float gap = field(p + n * 0.006 + source * d).x;
        shadow = min(shadow, clamp(10.0 * gap / d, 0.0, 1.0));
        d += max(0.015, gap);
    }
    diffuse *= shadow;
    vec3 spec = vec3(1.0,0.83,0.61) * pow(max(dot(reflect(ray,n), source), 0.0), 95.0) * shadow * 2.9;
    if (id == 0.0) return core(p, rim, diffuse) + spec;
    float layer = mod(id - 1.0, 3.0);
    vec3 accent = tint(layer);
    if (id >= 7.0) return accent * 3.8;
    vec3 c = vec3(0.022,0.023,0.055) * (0.36 + diffuse) + spec;
    c += accent * (rim * 0.62 + 0.12 * diffuse);
    vec3 q = orbit(p, layer);
    if (id <= 3.0) {
        float angle = atan(q.z, q.x);
        float dash = smoothstep(-0.47, -0.37, sin(angle * 44.0));
        float marks = 1.0 - smoothstep(0.005, 0.011, abs(abs(q.y) - 0.036));
        c += accent * (0.14 + 2.4 * dash) * marks;
        c += gold * 0.8 * (1.0 - smoothstep(0.006, 0.012, abs(q.y)));
    } else {
        vec3 local = q - vec3(sign(q.x)*(1.11 + 0.41*layer), 0, 0);
        float bands = sin(local.y * 76.0 + 1.2 * sin(21.0*local.x + t*2.7));
        c += accent * (0.14 + 2.6 * rim + 0.42 * diffuse + 1.24 * smoothstep(0.77,0.98,bands));
    }
    return c;
}

vec3 orrery(vec2 pixel) {
    vec3 eye = vec3(0.82 * sin(0.66*t), 0.45 * sin(0.8*t), -4.78 + 0.31 * cos(0.96*t));
    vec3 ray = camera(-eye) * normalize(vec3(pixel, 1.90));
    vec3 c = vec3(0);
    float energy = 1.0;
    for (int bounce = 0; bounce < bounces; ++bounce) {
        float d = max(0.0, length(eye) - 2.15);
        float glow = 0.0;
        vec3 hit = vec3(1);
        for (int i=0; i<104; ++i) {
            hit = field(eye + ray*d);
            glow += exp(-hit.z*17.0) * min(0.08, hit.x);
            if (hit.x < 0.00065 || d > 8.0) break;
            d += hit.x;
        }
        c += energy * glow * mix(violet, ion, smoothstep(-0.6,0.6,ray.x)) * 1.65;
        if (hit.x >= 0.00065) {
            c += energy * cosmos(ray);
            break;
        }
        vec3 p = eye + ray*d;
        vec3 n = normalAt(p);
        c += energy * metal(p, ray, n, hit.y);
        energy *= hit.y == 0.0 ? 0.76 : 0.51;
        ray = reflect(ray, n);
        eye = p + n * 0.003;
        if (bounce == bounces - 1) c += energy * cosmos(ray);
    }
    return c;
}

void main() {
#ifdef EXTREME
    // Rotated four-sample grid. The four rays have distinct x and y values
    // so even edges parallel to the pixel axes get four coverage levels.
    const vec2 offsets[4] = vec2[4](
        vec2(-0.375, -0.125), vec2(0.125, -0.375),
        vec2(0.375, 0.125), vec2(-0.125, 0.375)
    );
    vec3 c = vec3(0);
    for (int i = 0; i < 4; ++i) {
        c += orrery(screen + offsets[i] / 1080.0);
    }
    c *= 0.25;
#else
    vec3 c = orrery(screen);
#endif
    color = vec4(finishColor(c, screen), 1);
}
