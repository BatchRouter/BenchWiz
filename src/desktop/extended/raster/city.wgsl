// Solar Arcade. Identical vertex counts, shading and camera on both APIs.
@group(0) @binding(0) var<uniform> clock: vec4f;

const ratio = 16.0 / 9.0;
const focus = 1.66;
const sun = vec3f(-0.355, 0.121, 0.927);
const apricot = vec3f(1.0, 0.33, 0.095);
const cyan = vec3f(0.048, 0.87, 1.0);
const iris = vec3f(0.71, 0.055, 0.95);

fn hash(v: vec2f) -> f32 {
    var p = fract(v.xyx * vec3f(0.1031, 0.1030, 0.0973));
    p += vec3f(dot(p, p.yzx + vec3f(33.33)));
    return fract((p.x + p.y) * p.z);
}

fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let s = fract(p);
    let f = s * s * (3.0 - 2.0 * s);
    return mix(mix(hash(i), hash(i + vec2f(1,0)), f.x),
               mix(hash(i + vec2f(0,1)), hash(i + vec2f(1,1)), f.x), f.y);
}

fn clouds(uv: vec2f) -> f32 {
    var p = uv;
    var a = 0.55;
    var value = 0.0;
    for (var i = 0; i < 6; i++) {
        value += a * noise(p);
        p = mat2x2f(1.6, 1.2, -1.2, 1.6) * p + vec2f(3.43, 7.7);
        a *= 0.49;
    }
    return value;
}

fn eye() -> vec3f {
    let t = clock.x;
    return vec3f(2.6 * sin(t*0.63), 19.0 + 5.0 * cos(t*0.71), -12.0 + t*8.6);
}

fn camera() -> mat3x3f {
    let t = clock.x;
    let forward = normalize(vec3f(0.13*cos(t*0.65), -0.184 + 0.099*sin(t*0.69), 1.0));
    let right = normalize(cross(vec3f(0,1,0), forward));
    let up = cross(forward, right);
    let bank = 0.09 * sin(t * 0.86);
    return mat3x3f(right*cos(bank) + up*sin(bank), up*cos(bank) - right*sin(bank), forward);
}

fn film(rgb: vec3f) -> vec4f {
    let c = max(rgb, vec3f(0));
    let mapped = c * (2.51 * c + 0.03) / (c * (2.43 * c + 0.59) + 0.14);
    return vec4f(pow(saturate(mapped), vec3f(0.4545)), 1.0);
}

fn dusk(ray: vec3f) -> vec3f {
    let distance = length(ray - sun);
    let horizon = mix(vec3f(0.24, 0.059, 0.17), vec3f(1.45,0.42,0.11), exp(-3.65 * distance));
    return horizon + apricot * (0.036 / (distance + 0.05) + 0.26 * exp(-6.0 * distance));
}

// A gas giant with an inclined ring passing both in front of and behind it.
fn planet(ray: vec3f, background: vec3f) -> vec3f {
    let center = vec3f(0.445, 0.201, 1.0);
    let axis = normalize(vec3f(-0.39, 0.95, 0.19));
    let projected = dot(center, ray);
    let offset = center - ray * projected;
    let radius = 0.184;
    let d = length(offset);
    var c = background + vec3f(0.25, 0.19, 0.58) * exp(-64.0 * abs(d - radius));
    var front = 100.0;
    if d < radius {
        front = projected - sqrt(max(0.0, radius*radius - d*d));
        let n = (ray * front - center) / radius;
        let latitude = dot(n, axis);
        let storm = clouds(n.xy * 5.0 + vec2f(clock.x * 0.03, latitude * 2.0));
        let stripes = noise(vec2f(1.1 + storm, 15.0 * latitude + 1.9 * storm));
        let pearl = mix(vec3f(0.11, 0.14, 0.46), vec3f(1.0, 0.48, 0.31), stripes);
        let silver = pow(saturate(1.0 + dot(n, ray)), 2.3);
        c = pearl * (0.047 + 1.08 * max(dot(n, normalize(sun - center)), 0.0));
        c += vec3f(0.33, 0.61, 1.5) * silver;
    }
    let ring = dot(center, axis) / max(dot(ray, axis), 0.0001);
    let r = length(ray * ring - center);
    if ring < front && r > 0.26 && r < 0.48 {
        let grain = noise(vec2f(r * 281.0, 0.73)) * noise(vec2f(r * 95.0, 7.0));
        let gap = smoothstep(0.003, 0.009, abs(r - 0.377));
        let band = vec3f(1.26, 0.76, 0.63) * grain * gap;
        c += band * smoothstep(0.26, 0.30, r) * (1.0 - smoothstep(0.43, 0.48, r));
    }
    return c;
}

fn sky(ray: vec3f) -> vec3f {
    let uv = ray.xz / (0.09 + abs(ray.y));
    let drift = vec2f(clock.x * 0.043, 0);
    let layer = clouds(uv * vec2f(0.51, 1.53) + drift);
    let vapor = clouds(uv * 2.7 + layer * 1.7 - drift);
    let stars = hash(floor(ray.xy * 580.0));
    let night = vec3f(0.01, 0.02, 0.093) + vec3f(1.9) * pow(stars, 380.0);
    let giant = planet(ray, night);
    let fog = 1.0 - smoothstep(0.01, 0.35, ray.y);
    var c = mix(giant, dusk(ray), fog);
    let haze = smoothstep(0.52, 0.99, layer + vapor * 0.27);
    let cloud = mix(vec3f(0.16, 0.036, 0.16), vec3f(1.55,0.41,0.20), vapor);
    c = mix(c, cloud, haze * 0.47 * smoothstep(0.015, 0.28, ray.y));
    let halo = length(ray - sun);
    return c + apricot * (0.049 / (0.008 + halo) + 2.0 * exp(-30.0 * halo))
             + vec3f(5.1, 2.7, 1.1) * (1.0 - smoothstep(0.058, 0.059, halo));
}

// The central canal mirrors the skyline. Running lights follow the edges.
fn canal(p: vec2f, ray: vec3f) -> vec3f {
    let left = abs(p.x);
    let lamp = 0.55 + 0.45 * sin(p.y * 1.8 - clock.x * 8.0);
    let n = clouds(vec2f(p.x * 0.67, p.y * 4.1 + clock.x));
    let reflects = reflect(ray, normalize(vec3f(0.07 * (n - 0.5), 1.0, 0.11 * (n - 0.5))));
    let glance = pow(max(dot(reflects, sun), 0.0), 145.0);
    let light = exp(-6.0 * abs(left - 5.5)) + 0.14 * exp(-0.94 * abs(left - 5.5));
    let tracks = mix(cyan, apricot, step(0.0, p.x)) * light * (0.39 + 3.2 * lamp);
    let water = vec3f(0.002, 0.041, 0.069) + 0.11 * dusk(reflects) + apricot * glance * 4.6;
    return water * (0.54 + 0.78 * n) + tracks;
}

struct Background {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(perspective, sample) direction: vec3f,
};

@vertex
fn horizon(@builtin(vertex_index) i: u32) -> Background {
    let screen = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    var out: Background;
    out.clip = vec4f(screen, 1.0, 1.0);
    out.direction = camera() * vec3f(screen * vec2f(ratio, 1.0), focus);
    return out;
}

@fragment
fn heavens(in: Background) -> @location(0) vec4f {
    let ray = normalize(in.direction);
    if ray.y >= 0.0 {
        return film(sky(ray));
    }
    let distance = -eye().y / ray.y;
    let pos = eye().xz + ray.xz * distance;
    return film(mix(canal(pos, ray), dusk(ray), 1.0 - exp(-distance * 0.016)));
}

struct Surface {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) @interpolate(flat) normal: vec3f,
    @location(2) @interpolate(flat) style: vec4f,
    @location(3) @interpolate(perspective, sample) panel: vec2f,
};

fn outline(index: u32) -> vec2f {
    let corners = array<vec2f, 8>(
        vec2f(1.0,0.71), vec2f(0.71,1.0), vec2f(-0.71,1.0), vec2f(-1.0,0.71),
        vec2f(-1.0,-0.71), vec2f(-0.71,-1.0), vec2f(0.71,-1.0), vec2f(1.0,-0.71)
    );
    return corners[index & 7u];
}

// Eight sides, six quadrilateral bands and a fan cap. The moving camera
// crosses a clear central avenue. Grid coordinates stay fixed in world space.
@vertex
fn tower(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> Surface {
    let cell = vec2f(f32(instance % 144u) - 72.0, f32(instance / 144u) - 9.0);
    let key = hash(cell);
    let seed = hash(cell.yx + vec2f(4.0, -3.0));
    let base = cell * 3.55 + vec2f(select(-6.5, 6.5, cell.x >= 0.0), 0.0);
    let business = smoothstep(7.0, 31.0, abs(base.x));
    let h = 2.1 + 6.9 * key + (4.1 + 21.0 * business) * seed * seed;
    let splice = (0.56 + key * 0.28) * h;
    let heights = array<f32, 8>(-0.1, 0.34, splice-0.17, splice, h-0.33, h, h + 0.19, h + 0.19);
    let widths = array<f32, 8>(1.60, 1.40, 1.40, 1.14, 1.14, 0.93, 0.93, 0.0);

    let side = vertex / 39u;
    let band = vertex % 39u / 6u;
    let corner = vertex % 39u - band * 6u;
    let right = corner == 1u || corner == 4u || corner == 5u;
    let upper = corner == 2u || corner == 3u || corner == 5u;
    let level = band + u32(upper);
    let a = outline(side);
    let b = outline(side + 1u);
    let wall = normalize(a + b);
    let top = band == 6u;
    let rise = widths[band] - widths[band + 1u];
    let span = heights[band + 1u] - heights[band];
    let normal = select(normalize(vec3f(wall.x * span, rise, wall.y * span)), vec3f(0,1,0), top);
    let corner_pos = select(a,b,right);
    let xz = base + corner_pos * widths[level] * (0.83 + 0.17 * seed);
    let pos = vec3f(xz.x, heights[level], xz.y);
    let view = (pos - eye()) * camera();
    var out: Surface;
    out.clip = vec4f(view.xy * vec2f(1.0/ratio, 1.0) * focus, view.z - 0.1, view.z);
    out.world = pos;
    out.normal = normal;
    out.panel = vec2f(f32(right), pos.y);
    out.style = vec4f(seed, key, h, f32(band));
    return out;
}

// Reconstruct the nearest block analytically. A signed distance to its eight
// walls and roof provides contact shadows on the shoulders and glass.
fn block_sample(p: vec3f) -> vec3f {
    let shift = select(-6.5, 6.5, p.x >= 0.0);
    let cell = round((p.xz - vec2f(shift, 0)) / 3.55);
    let center = cell * 3.55 + vec2f(shift, 0);
    let key = hash(cell);
    let seed = hash(cell.yx + vec2f(4.0, -3.0));
    let business = smoothstep(7.0, 31.0, abs(center.x));
    let h = 2.1 + 6.9 * key + (4.1 + 21.0 * business) * seed * seed;
    let width = select(1.40, 1.14, p.y > (0.56 + key * 0.28) * h);
    let delta = abs(p.xz - center);
    let edge = max(max(delta.x,delta.y), (delta.x + delta.y) / 1.71);
    let side = edge - width * (0.83 + 0.17 * seed);
    let d = max(side, p.y - h);
    return vec3f(select(5.0 - abs(p.x), d, abs(p.x) >= 5.0), key, seed);
}

fn visibility(origin: vec3f, direction: vec3f) -> f32 {
    var occlusion = 1.0;
    var step_size = 0.14;
    for (var i = 0; i < 16; i++) {
        let p = origin + direction * step_size;
        let d = block_sample(p).x;
        occlusion = min(occlusion, 6.0 * max(0.0, d) / step_size);
        step_size += max(0.16, d * 1.25);
        if occlusion == 0.0 || p.y > 36.0 {break;}
    }
    return occlusion;
}

fn city_reflection(origin: vec3f, direction: vec3f) -> vec3f {
    var travel = 0.13;
    var c = dusk(direction);
    for (var i = 0; i < 22; i++) {
        let p = origin + direction * travel;
        if p.y > 36.0 || p.y < 0.0 {break;}
        let info = block_sample(p);
        if info.x < 0.054 {
            let glass = mix(cyan, iris, info.y);
            let pulse = cos(0.8 * (p.x + p.z) + 1.9 * clock.x);
            let window = noise(vec2f(p.x + p.z, p.y) * vec2f(5.0,2.0));
            let shine = smoothstep(0.55,0.94,window);
            c = glass * (0.028 + shine * info.z * 1.5 + 0.057*pulse);
            break;
        }
        travel += max(0.077, 0.95 * info.x);
    }
    return c;
}

fn lamp(p: vec3f, tint: vec3f, world: vec3f, n: vec3f, v: vec3f) -> vec3f {
    let d = p - world;
    let l = normalize(d);
    let specular = pow(saturate(dot(n, normalize(l + v))), 36.0);
    let diffuse = max(dot(n,l), 0.0);
    return tint * (0.19 * diffuse + 1.3 * specular) / (1.0 + 0.019 * dot(d,d));
}

@fragment
fn facade(in: Surface) -> @location(0) vec4f {
    let t = clock.x;
    let n = in.normal;
    let v = normalize(eye() - in.world);
    let distance = length(eye() - in.world);
    let r = reflect(-v,n);
    let seed = in.style.x;
    let key = in.style.y;
    let band = in.style.w;
    let ore = mix(vec3f(0.015,0.048,0.13), vec3f(0.182,0.060,0.032), seed);
    let warm = max(dot(n,sun),0.0);
    let rim = pow(1.0 - saturate(dot(n,v)), 3.2);
    let glint = pow(saturate(dot(r,sun)), 60.0);
    let origin = in.world + n * 0.115;
    let lit_side = visibility(origin, sun);
    let reflected = city_reflection(origin, r);
    var c = ore * (0.24 + lit_side * warm * 1.8) + reflected * (0.17 + 0.31 * rim);
    c += apricot * glint * 5.0 * lit_side;
    let accent = mix(cyan, iris, smoothstep(0.43,0.66,key));
    let floor_pos = in.panel * vec2f(5.0, 2.05);
    let pane = abs(fract(floor_pos) - 0.5);
    let lit = hash(floor(floor_pos) + in.style.xy * 27.0);
    let window = 1.0 - smoothstep(0.26,0.43,max(pane.x,1.33*pane.y));
    let night = mix(accent, vec3f(1.0,0.51,0.19), step(0.71, lit));
    let interior = window * smoothstep(0.47, 0.94, lit);
    let height = in.style.z - in.world.y;
    let ledge = exp(-14.0 * abs(height - 0.28));
    let beacon = 0.5 + 0.5 * cos(2.4*t + seed * 20.0);
    if band == 1.0 || band == 3.0 {
        c += night * interior * (0.14 + 1.27 * seed);
        c += accent * exp(-56.0 * abs(in.panel.x - 0.15)) * (0.20 + beacon * 0.9);
    } else if band == 6.0 {
        let tile = fract(in.world.xz * 2.0);
        let rail = 1.0 - smoothstep(0.012, 0.05, min(tile.x, tile.y));
        c += ore * (0.65 + rail) + accent * beacon * 0.15;
    } else {
        c += accent * (0.08 + 0.69 * beacon + 2.8 * ledge);
    }
    // Opposing streams of lights race along the two sides of the canal.
    for (var i = 0; i < 8; i++) {
        let lane = f32(i % 2)*2.0 - 1.0;
        let z = 89.0 * fract(f32(i)*0.239 + t*(0.14 + 0.028*lane)) + eye().z;
        let point = vec3f(4.3*lane, 8.0 + sin(f32(i)*3.3+t*2.7)*6.0, z);
        c += lamp(point, select(cyan, apricot, lane > 0.0) * 2.0, in.world, n, v);
    }
    c *= smoothstep(-1.0, 5.5, in.world.y);
    let haze = mix(vec3f(0.019, 0.036, 0.11), dusk(-v), smoothstep(4.0, 62.0, distance));
    return film(mix(c, haze, 1.0-exp(-distance*0.009)));
}

struct Glider {
    @builtin(position) clip: vec4f,
    @location(0) local: vec2f,
    @location(1) @interpolate(flat) style: vec3f,
};

// Two opposing sets of elevated traffic lanes. Wrap the streams 180 units
// ahead of the eye so every camera position gets the same number of vehicles.
@vertex
fn shuttle(@builtin(vertex_index) vertex: u32, @builtin(instance_index) i: u32) -> Glider {
    let quad = array<vec2f,6>(vec2f(-1,-1),vec2f(1,-1),vec2f(-1,1),
                              vec2f(-1,1),vec2f(1,-1),vec2f(1,1));
    let local = quad[vertex];
    let speed = select(1.0, -1.0, (i & 1u) != 0u);
    let line = f32((i / 2u) % 4u);
    let key = hash(vec2f(f32(i),41));
    let height = 2.8 + line * 3.3 + 0.35*cos(f32(i) + clock.x*1.14);
    let x = speed * (2.12 + 1.19 * cos(line * 3.0) + 0.24 * sin(clock.x * 2.0 + f32(i)));
    let z = 180.0 * fract((f32(i/8u)+key*0.78)/10.0 + clock.x * (0.109*speed - 8.6/180.0));
    let world = vec3f(x + local.x*0.86, height + 0.28*local.y, eye().z + z + (3.4*local.y - 2.0)*speed);
    let view = (world - eye()) * camera();
    var out: Glider;
    out.clip = vec4f(view.xy * vec2f(1.0/ratio, 1.0) * focus, view.z - 0.1, view.z);
    out.local = local;
    out.style = vec3f(speed, key, z);
    return out;
}

@fragment
fn vehicle(in: Glider) -> @location(0) vec4f {
    let x = abs(in.local.x);
    let y = in.local.y;
    let tint = select(cyan, apricot, in.style.x < 0.0);
    let wake = abs(x - 0.307);
    let thruster = exp(-30.0 * wake) + 0.18 * exp(-6.0 * wake);
    if y < 0.41 {
        let intensity = thruster * smoothstep(-1.0,0.41,y);
        return vec4f(film(tint * intensity * 3.0).rgb, saturate(2.4 * intensity));
    }
    let nose = 1.0 - 0.71 * x;
    let wing = 0.68 - 0.31 * x;
    if y > max(nose, wing) || y < 0.41 + 0.08 * x * x {discard;}
    let cockpit = 1.0 - smoothstep(0.099, 0.132, length(vec2f(x, y - 0.729)));
    let stripe = exp(-14.0 * abs(x-0.31));
    let plating = mix(vec3f(0.015,0.036,0.071), vec3f(0.72,0.33,0.19), y*in.style.y);
    let c = plating * (1.0 - 0.98 * cockpit) + tint * (stripe + 0.019);
    return film(mix(c, vec3f(0.43,0.11,0.09), saturate(in.style.z / 170.0)));
}
