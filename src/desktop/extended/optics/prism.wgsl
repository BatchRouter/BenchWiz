enable wgpu_ray_query;

@group(0) @binding(0) var<uniform> clock: vec4f;
@group(0) @binding(1) var scene: acceleration_structure;
@group(0) @binding(2) var<storage, read> normals: array<vec4f>;
@group(0) @binding(3) var film: texture_storage_2d<rgba8unorm, write>;

const aqua = vec3f(0.028, 0.79, 1.0);
const ember = vec3f(1.0, 0.165, 0.035);
const ivory = vec3f(1.0, 0.72, 0.42);

fn intersect(eye: vec3f, dir: vec3f, end: f32, flags: u32) -> RayIntersection {
    var query: ray_query;
    rayQueryInitialize(&query, scene, RayDesc(flags, 0xffu, 0.0007, end, eye, dir));
    // Every triangle is opaque, so traversal runs to completion on the
    // first proceed. There are no candidate intersections to confirm.
    rayQueryProceed(&query);
    return rayQueryGetCommittedIntersection(&query);
}

fn ambient(dir: vec3f, sun: vec3f) -> vec3f {
    let up = max(dir.y, 0.);
    let sky = mix(vec3f(0.94, 0.32, 0.10), vec3f(0.012, 0.034, 0.16), sqrt(up));
    let disk = max(0., dot(dir,sun));
    let skybox = 2.8 * aqua * smoothstep(0.965, 0.985, abs(dir.x));
    return sky + skybox + ivory * (14. * pow(disk, 620.) + 0.74 * pow(disk, 9.));
}

fn gallery(start: vec3f, direction: vec3f, t: f32, sample_offset: vec2f) -> vec3f {
    var origin = start;
    var dir = direction;
    var energy = vec3f(1.);
    var result = vec3f(0.);
    let sun = normalize(vec3f(0.57 * sin(0.59 * t) + 0.53, 0.65, 1.) + 0.05 * vec3f(sample_offset,0.));
    let key = vec3f(2.6 * cos(1.39 * t), 4.65 + 1.2 * sin(t), 4.1 + 1.9 * sin(t * 1.39))
              + vec3f(sample_offset.x,0.,sample_offset.y) * 0.65;
    for (var bounce = 0u; bounce < 3u; bounce++) {
        let hit = intersect(origin, dir, 90., 0u);
        if hit.kind == RAY_QUERY_INTERSECTION_NONE {
            result += energy * ambient(dir,sun);
            break;
        }
        let p = origin + dir * hit.t;
        let index = 3u * hit.primitive_index;
        let bc = hit.barycentrics;
        let a = normals[index];
        let b = normals[index+1u];
        let c = normals[index+2u];
        var n = normalize(a.xyz * (1.-bc.x-bc.y) + b.xyz * bc.x + c.xyz * bc.y);
        if dot(n,dir) > 0. { n = -n; }
        let surface = u32(a.w);
        if surface >= 4u {
            let glow = select(select(ember, ivory, surface == 6u), aqua, surface == 4u);
            let pulse = 0.7 + 0.3 * cos(p.z * 1.6 - t * 5.);
            result += energy * (4.1 + 3.8 * pulse) * glow;
            break;
        }

        var pigment = vec3f(0.12,0.16,0.24);
        var mirror = vec3f(0.15,0.16,0.2);
        if surface == 0u {
            // Polished stone with gold inlays and a long cyan guide light.
            let grid = abs(fract((p.xz + 0.75) / 1.5) - 0.5);
            let join = smoothstep(0.493, 0.497, max(grid.x,grid.y));
            pigment = mix(vec3f(0.018,0.035,0.072), vec3f(0.66,0.39,0.12), join);
            mirror = vec3f(0.38,0.44,0.6);
            result += energy * 0.37 * aqua * exp(-4.3 * abs(abs(p.x) - 2.9));
        } else if surface == 2u {
            pigment = vec3f(0.53,0.21,0.04);
            mirror = vec3f(0.64,0.29,0.09);
        } else if surface == 3u {
            pigment = vec3f(0.13,0.18,0.24);
            mirror = vec3f(0.78,0.91,0.99);
        }

        let delta = key - p;
        let r = length(delta);
        let lamp = delta / r;
        let offset = p + n * 0.002;
        // Flag 4 terminates at the first blocker. Local and directional
        // lights have different shadow-ray lengths.
        let sun_hit = intersect(offset, sun, 90., 4u);
        let key_hit = intersect(offset, lamp, r, 4u);
        let sky_light = select(0., 1., sun_hit.kind == RAY_QUERY_INTERSECTION_NONE);
        let key_light = select(0., 1., key_hit.kind == RAY_QUERY_INTERSECTION_NONE);
        let power = 33. * key_light / (1. + r*r);
        let diffuse = 0.09 + 0.085 * n.y + 2.65 * sky_light * ivory * max(dot(n,sun),0.);
        let local = power * aqua * max(dot(lamp,n),0.);
        let fresnel = pow(1. - clamp(dot(-dir,n),0.,1.), 4.);
        let reflected = reflect(dir,n);
        let gloss = 6. * power * aqua * pow(max(dot(reflected,lamp),0.),118.);
        let atmosphere = exp(-0.012 * hit.t);
        result += energy * ((pigment * (diffuse + local) + gloss) * atmosphere
                            + vec3f(0.043,0.064,0.16) * (1. - atmosphere));
        energy *= mix(mirror, vec3f(0.93), fresnel) * atmosphere;
        origin = offset;
        dir = reflected;
        if bounce == 2u {
            result += energy * ambient(dir,sun);
        }
    }
    return result;
}

@compute @workgroup_size(8, 8)
fn trace(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(film);
    if any(id.xy >= size) { return; }
    let pixel = vec2f(id.xy) + 0.5 - 0.5 * vec2f(size);
    let t = clock.x;
    let eye = vec3f(1.85 * sin(0.8*t - 1.2), 1.8 + 0.76 * sin(t), -4.4 + 0.54 * t);
    let front = normalize(vec3f(0.,2.34,4.6) - eye);
    let right = normalize(cross(vec3f(0,1,0),front));
    let up = cross(front,right);
    // Four deterministic subpixel samples also cover different points on
    // the two light sources. Average in linear space before tone mapping.
    let offsets = array<vec2f,4>(vec2f(-0.375,-0.125), vec2f(0.125,-0.375),
                                vec2f(-0.125,0.375), vec2f(0.375,0.125));
    var radiance = vec3f(0.);
    for (var i = 0u; i < 4u; i++) {
        let uv = (pixel + offsets[i]) * vec2f(2., -2.) / f32(size.y);
        let dir = normalize(front * 2.05 + uv.x * right + uv.y * up);
        radiance += gallery(eye,dir,t,offsets[i]) * (1. - 0.112 * dot(uv, uv));
    }
    let light = radiance * 0.245;
    let mapped = light * (2.51 * light + 0.03) / (light * (2.43 * light + 0.59) + 0.14);
    textureStore(film, id.xy, vec4f(pow(clamp(mapped,vec3f(0.),vec3f(1.)), vec3f(0.46)),1.));
}
