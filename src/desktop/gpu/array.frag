in vec3 world;
flat in vec3 eye;
flat in vec3 normal;
flat in vec3 mineral;
flat in float crown;
in vec2 local;
in vec2 projected;
in float depth;
out vec4 color;

vec3 pointLight(vec3 pos, vec3 tint, vec3 view) {
    vec3 delta = pos - world;
    vec3 l = normalize(delta);
    float diffuse = max(dot(normal, l), 0.0);
    float specular = pow(max(dot(normal, normalize(l + view)), 0.0), 54.0);
    return tint * (diffuse * mineral + 2.5 * specular) / (1.0 + 0.006 * dot(delta, delta));
}

void main() {
    vec3 view = normalize(eye - world);
    float side = crown - world.y;
    float rim = pow(1.0 - clamp(dot(view, normal), 0.0, 1.0), 3.2);
    vec3 c = mineral * (0.054 + 0.18 * max(normal.y,0.0));
    c += pointLight(vec3(17.0*cos(t), 24, 21.0*sin(t)), vec3(0.9,1.3,1.2), view);
    c += pointLight(vec3(30.0*sin(t), 17, -25.0*cos(t)), vec3(2.1,1.44,0.35), view);
    c += pointLight(vec3(-21, 12, 19.0*sin(1.7*t)), vec3(0.2,0.87,1.1), view);
    c += pointLight(vec3(13.0*cos(t*1.6), 13, -12.0*sin(t*1.6)), vec3(1.8,1.3,0.57), view);

    // Gilded edges and pulses of light travel across the moving crystals.
    vec3 glow = mix(vec3(0.023,1.0,0.72), vec3(1,0.49,0.056), smoothstep(0.07,0.46,mineral.r));
    float flow = 0.5 + 0.5 * sin(world.x*0.19 + world.z*0.36 - t*4.3);
    vec3 r = reflect(-view,normal);
#ifdef EXTREME
    // Two counter-rotating crowns of moving spot highlights. Offset heights
    // make these lights visible on both the bevels and recessed crystal faces.
    for (int i = 0; i < 8; ++i) {
        float angle = float(i) * 1.57079633;
        bool outer = i >= 4;
        angle += outer ? t * 0.63 + 0.78539816 : -t * 1.14;
        float radius = outer ? 49.0 : 17.0;
        vec3 pos = vec3(cos(angle) * radius, 16.0 + 5.0 * sin(angle * 2.0 + t), sin(angle) * radius);
        vec3 lamp = outer ? vec3(0.35, 0.60, 1.0) : vec3(0.97, 0.38, 0.13);
        c += pointLight(pos, lamp, view);
    }
#endif
    float streak = smoothstep(0.75,0.98,sin(r.z*6.0 + 3.0*r.x + 2.4*t));
    c += glow * (0.17 * rim + 0.18 * streak);
    if (normal.y > 0.95) {
        float hex = max(abs(local.y), dot(abs(local),vec2(0.8660254,0.5)));
        float border = 1.0 - smoothstep(0.01,0.036,abs(hex - 0.57));
        c += glow * border * (0.1 + 1.2 * pow(flow,6.0));
#ifdef EXTREME
        // A rotating set of facets catches the light below the gilded rim.
        float facets = cos(6.0 * atan(local.y, local.x) + 32.0 * hex - 2.5 * t);
        c += glow * smoothstep(0.76, 1.0, facets) * (1.0 - smoothstep(0.23, 0.41, hex)) * flow;
#endif
        c += vec3(1,0.88,0.65) * smoothstep(0.954,1.0,flow) * exp(-24.0*dot(local,local));
    } else {
        c += glow * (0.17 + 1.7 * flow) * exp(-36.0*abs(side-0.31));
        c += glow * exp(-2.0*side) * (0.11 + 0.8 * mineral.r);
    }
    c *= 0.10 + 0.90 * smoothstep(-1.0, 6.0, world.y);
#ifdef EXTREME
    float fog = smoothstep(74.0, 204.0, depth);
#else
    float fog = smoothstep(42.0, 94.0, depth);
#endif
    c = mix(c, vec3(0.003,0.045,0.06), fog);
    color = vec4(finishColor(c, projected/depth), 1);
}
