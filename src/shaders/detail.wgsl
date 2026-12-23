// The inked look: Bevy's lighting on the baked surface library, turned into flat colour and hatching.
// Textures are projected along three axes in the mesh's own space (uv + uv_b.x carry the local
// position), so sculpted shapes need no unwrapping and nothing swims when a figure moves.
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_types,
    pbr_functions::{alpha_discard, apply_pbr_lighting},
    forward_io::{Vertex, VertexOutput, FragmentOutput},
    mesh_functions,
    mesh_view_bindings::{globals, view},
    view_transformations::position_world_to_clip,
}

struct Detail {
    // side layer, top layer (-1 = none), texture repeats per unit, relief strength
    layers: vec4<f32>,
    // roughness in the pits, roughness on the ridges, sway, albedo gain
    surf: vec4<f32>,
    // rgb: light from the deepest cracks, w: soft-skin amount
    glow: vec4<f32>,
    // x: brightness at which light turns to shade, y: 1 = ground
    ink: vec4<f32>,
}

@group(2) @binding(100) var<uniform> detail: Detail;
@group(2) @binding(101) var library: texture_2d_array<f32>;
@group(2) @binding(102) var library_sampler: sampler;

const RELIEF: i32 = 14;

struct Surface { color: vec3<f32>, bump: vec3<f32>, height: f32 }

// One side of a surface: colour, relief direction and height. The gradients come from outside, so
// sides that do not show can be skipped.
fn side(layer: i32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, w: f32, s: ptr<function, Surface>) -> vec2<f32> {
    // Inked surfaces keep only the broad shapes of the texture.
    let broad = exp2(mix(4.5, 1.2, detail.ink.y));
    let c = textureSampleGrad(library, library_sampler, uv, layer, dx * broad, dy * broad).rgb;
    let r = textureSampleGrad(library, library_sampler, uv, layer + RELIEF, dx, dy).rgb;
    (*s).color += c * c * w;
    (*s).height += r.z * w;
    return (r.xy * 2.0 - 1.0) * w;
}

fn relief(layer: i32, uv: vec2<f32>) -> vec3<f32> {
    let r = textureSample(library, library_sampler, uv, layer + RELIEF).rgb;
    return vec3(r.xy * 2.0 - 1.0, r.z);
}

fn triplanar(layer: i32, p: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>, n: vec3<f32>) -> Surface {
    var w = pow(abs(n), vec3(5.0));
    // Most surfaces face one way: sides that would add next to nothing are left out.
    w = max(w / (w.x + w.y + w.z) - 0.06, vec3(0.0));
    w = w / (w.x + w.y + w.z);
    var s = Surface(vec3(0.0), vec3(0.0), 0.0);
    if w.x > 0.0 {
        let r = side(layer, p.zy, dx.zy, dy.zy, w.x, &s);
        s.bump += vec3(0.0, r.y, r.x);
    }
    if w.y > 0.0 {
        let r = side(layer, p.xz, dx.xz, dy.xz, w.y, &s);
        s.bump += vec3(r.x, 0.0, r.y);
    }
    if w.z > 0.0 {
        let r = side(layer, p.xy, dx.xy, dy.xy, w.z, &s);
        s.bump += vec3(r.x, r.y, 0.0);
    }
    return s;
}

// The larger copy of a rock texture is turned a quarter, so the two never line up.
fn turned(v: vec3<f32>) -> vec3<f32> {
    return vec3(v.y, -v.x, v.z);
}

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.547);
}

// Woven and printed patterns, wrapped around the garment. tools/bake/cast.py packs the kind, the
// repeats around the body and the thread colour into one number. `width` is how much of the garment a
// pixel covers.
fn weave(at: vec3<f32>, packed: f32, width: f32) -> vec4<f32> {
    let v = u32(packed + 0.5);
    let kind = v >> 15u;
    var repeats = array<f32, 8>(4.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 24.0);
    let n = repeats[(v >> 12u) & 7u];
    let c = vec3(f32((v >> 8u) & 15u), f32((v >> 4u) & 15u), f32(v & 15u)) / 15.0;
    let girth = select(0.44, 0.15, n < 9.0);
    let size = girth / n;
    let turn = atan2(at.x, at.z + 1e-6) / 6.2831853 * n;
    var q = vec2(turn, at.y / size);
    let soft = clamp(width / size, 0.02, 0.6);
    var d = 1.0; // below 0 = thread
    switch kind {
        case 1u: { d = abs(fract(q.y * 0.9) - 0.5) - 0.23; }
        case 2u: { d = abs(fract(q.x) - 0.5) - 0.22; }
        case 3u: { q.x += 0.5 * (floor(q.y) % 2.0); d = length(fract(q) - 0.5) - 0.24; }
        case 4u: {
            q.x += 0.5 * (floor(q.y) % 2.0);
            let cell = floor(q);
            let f = fract(q) - 0.5 + (vec2(hash(cell), hash(cell + 7.0)) - 0.5) * 0.22;
            let a = atan2(f.y, f.x) + hash(cell + 3.0) * 6.0;
            let r = length(f);
            d = max(r - 0.27 - 0.11 * cos(a * 5.0), 0.085 - r);
        }
        case 5u: { let f = abs(fract(q) - 0.5); d = min(f.x, f.y) - 0.12; }
        case 6u: {
            // Overlapping fans.
            let row = floor(q.y * 2.0);
            d = 1.0;
            for (var i = 1; i >= 0; i--) {
                let y = row - f32(i);
                let f = vec2(fract(q.x + 0.5 * (y % 2.0)) - 0.5, q.y - y * 0.5);
                let r = length(f);
                if r < 0.56 { d = abs(fract(r * 5.4) - 0.5) - 0.24; }
            }
        }
        case 7u: {
            q.x += 0.5 * (floor(q.y) % 2.0);
            let f = abs(fract(q) - 0.5);
            let r = f.x * 1.25 + f.y;
            d = min(abs(r - 0.38) - 0.055, r - 0.17);
        }
        default: { d = abs(fract(q.y * 0.55 + 0.30 * abs(fract(q.x) - 0.5) * 2.0) - 0.5) - 0.17; }
    }
    return vec4(c * c, 1.0 - smoothstep(-soft, soft, d));
}

// Flat colour, one step of violet shade with hatching along its edge. The alpha channel carries
// the surface direction, which ink.wgsl turns into contour lines.
fn inked(pbr: pbr_types::PbrInput, lit: vec3<f32>, at: vec2<f32>) -> vec4<f32> {
    let grey = vec3(0.30, 0.55, 0.15);
    let base = pbr.material.base_color.rgb;
    let level = dot(lit, grey) / max(dot(base, grey), 0.02) / detail.ink.x;
    let px = view.viewport.w / 1080.0;
    let line = abs(fract((at.x + at.y * 0.8) / (7.0 * px)) - 0.5) * 2.0;
    let half_tone = smoothstep(mix(0.45, 0.22, detail.ink.y), mix(1.05, 0.72, detail.ink.y), level);
    let light = smoothstep(-0.12, 0.12, half_tone - mix(0.5, 0.14 + 0.72 * line, 0.85));
    let vivid = max(mix(vec3(dot(base, grey)), base, 1.32), vec3(0.0));
    let sunny = vivid * vec3(1.42, 1.30, 1.16) + 0.015;
    let shade = vivid * vec3(0.52, 0.46, 0.82) + vec3(0.012, 0.006, 0.040);
    let c = mix(shade, sunny, light) + pbr.material.emissive.rgb * 0.5;
    let facing = dot(pbr.world_normal, normalize(vec3(0.55, 0.62, 0.56)));
    return vec4(c, 0.42 + 0.36 * facing);
}

// Whoever a rewind brings back: moonlit paper, with only a hint of the costume's own light and dark.
fn ghostly(c: vec3<f32>) -> vec3<f32> {
    let grey = sqrt(clamp(dot(c, vec3(0.30, 0.55, 0.15)), 0.0, 1.0));
    return mix(vec3(0.26, 0.42, 0.78), vec3(0.86, 0.97, 1.0), grey) + c * 0.06;
}

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let m = mesh_functions::get_world_from_local(v.instance_index);
    var wp = mesh_functions::mesh_position_local_to_world(m, vec4(v.position, 1.0));
#ifdef VERTEX_COLORS
    let k = v.color.a * detail.surf.z;
    let t = globals.time;
    let gust = 0.55 + 0.45 * sin(t * 0.5 + wp.x * 0.13);
    wp.x += k * gust * (sin(t * 1.9 + wp.x * 0.7 + wp.z) * 0.6 + sin(t * 4.3 + wp.x * 2.9) * 0.25 + 0.5);
    wp.z += k * gust * cos(t * 1.6 + wp.x * 1.3) * 0.4;
    out.color = vec4(v.color.rgb, mix(v.color.a, 1.0, step(0.0001, detail.surf.z)));
#endif
    out.world_position = wp;
    out.position = position_world_to_clip(wp.xyz);
#ifdef VERTEX_NORMALS
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index);
#endif
#ifdef VERTEX_UVS_A
    out.uv = v.uv;
#endif
#ifdef VERTEX_UVS_B
    out.uv_b = v.uv_b;
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    out.instance_index = v.instance_index;
#endif
    return out;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(pbr.material, pbr.material.base_color);
    var relief_line = 0.0;
#ifdef VERTEX_UVS_B
    if detail.layers.x >= 0.0 {
        let local = vec3(in.uv, in.uv_b.x);
        // Rotation between world and local space, recovered from screen derivatives.
        let lx = dpdx(local);
        let ly = dpdy(local);
        let wx = dpdx(in.world_position.xyz);
        let wy = dpdy(in.world_position.xyz);
        let ln = cross(lx, ly);
        let wn = cross(wx, wy);
        // Seen edge on, a triangle has no usable derivatives: it keeps the plain normal.
        let sound = length(ln) > 1e-4 * length(lx) * length(ly) && length(wn) > 1e-4 * length(wx) * length(wy);
        let ll = max(length(ln), 1e-12);
        let wl = max(length(wn), 1e-12);
        let n = pbr.N;
        // world -> local for the smooth normal, using the dual basis of (wx, wy, wn)
        let turned_n = lx * dot(cross(wy, wn), n) / (wl * wl) + ly * dot(cross(wn, wx), n) / (wl * wl)
            + ln / ll * dot(wn, n) / wl * sqrt(ll / wl);
        let steady = sound && dot(turned_n, turned_n) > 1e-12;
        let nl = normalize(select(n, turned_n, steady));
#ifdef VERTEX_COLORS
        // Outside the branch: neighbouring pixels may well belong to another garment.
        let width = length(fwidth(local));
        if in.uv_b.y > 0.5 && detail.layers.y < 0.0 {
            let w = weave(local, in.uv_b.y, width);
            pbr.material.base_color = vec4(mix(pbr.material.base_color.rgb, w.rgb, w.a * smoothstep(0.35, 0.65, 1.0 - in.color.a)), 1.0);
        }
#endif
        let p = local * detail.layers.z;
        let px = lx * detail.layers.z;
        let py = ly * detail.layers.z;
        var s = triplanar(i32(detail.layers.x), p, px, py, nl);
        var rough = mix(detail.surf.x, detail.surf.y, s.height);
        let broad = relief(3, local.xy * detail.layers.z * 0.13 + local.z * 0.05).z;
        if detail.layers.y >= 0.0 {
            // A second, larger and offset copy takes over in patches, so stones never line up.
            if broad > 0.39 {
                let far = triplanar(i32(detail.layers.x), turned(p) * 0.61 + 0.37, turned(px) * 0.61, turned(py) * 0.61, turned(nl));
                let patch_k = smoothstep(0.44, 0.56, broad + (far.height - s.height) * 0.12);
                s.color = mix(s.color, far.color, patch_k);
                s.bump = mix(s.bump, vec3(-far.bump.y, far.bump.x, far.bump.z), patch_k);
                s.height = mix(s.height, far.height, patch_k);
            }
            // Bedding: faint darker and paler bands, as in a real cutting.
            let bed = relief(4, vec2(local.x * 0.012 + local.z * 0.01, local.y * 0.17 + broad * 0.10)).z;
            s.color *= 0.62 + 0.72 * bed;
            // Ground cover creeps over the edge where the rock is low.
            let cover = in.uv_b.y;
            let k = smoothstep(0.32, 0.62, cover * 1.15 + (0.5 - s.height) * 0.45 * step(0.02, cover));
            if k > 0.0 {
                let t2 = triplanar(i32(detail.layers.y), p * 1.35, px * 1.35, py * 1.35, nl);
                s.color = mix(s.color, t2.color, k);
                s.bump = mix(s.bump, t2.bump * 0.8, k);
                s.height = mix(s.height, 1.0, k);
                rough = mix(rough, 0.92, k);
            }
        }
        let gain = detail.surf.w * mix(1.0, 0.72 + 0.56 * broad, step(0.0, detail.layers.y));
        pbr.material.base_color = vec4(pbr.material.base_color.rgb * s.color * gain, pbr.material.base_color.a);
        if detail.ink.y > 0.5 {
            // Stones, cracks and turf get their own pen lines and a flatter fill.
            let cut = smoothstep(0.47, 0.53, s.height);
            relief_line = 0.17 * cut;
            pbr.material.base_color *= 0.80 + 0.30 * cut;
        }
        pbr.material.perceptual_roughness = clamp(rough, 0.05, 1.0);
        let g = s.bump * detail.layers.w * 0.2 * (1.0 - detail.ink.y);
        let gw = (wx * dot(cross(ly, ln), g) + wy * dot(cross(ln, lx), g)) / (ll * ll) + wn / wl * dot(ln, g) / ll * sqrt(wl / ll);
        let tilt = (gw - n * dot(n, gw)) / max(sqrt(wl / ll), 1e-6);
        pbr.N = normalize(n + select(vec3(0.0), tilt, steady));
        let crack = 1.0 - smoothstep(0.02, 0.30, s.height);
        let beat = 0.65 + 0.35 * sin(globals.time * 0.9 + in.world_position.x * 0.8 + in.world_position.y * 1.7);
        pbr.material.emissive = vec4(pbr.material.emissive.rgb + detail.glow.rgb * crack * beat, pbr.material.emissive.a);
    }
#endif
    // Light bleeding through thin skin: warm lift at grazing angles.
    let rim = pow(1.0 - saturate(dot(pbr.N, pbr.V)), 3.0);
    pbr.material.emissive = vec4(pbr.material.emissive.rgb + pbr.material.base_color.rgb * vec3(1.0, 0.32, 0.18) * rim * detail.glow.w, pbr.material.emissive.a);
    var out: FragmentOutput;
    out.color = inked(pbr, apply_pbr_lighting(pbr).rgb, in.position.xy);
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    if mesh_functions::get_tag(in.instance_index) == 1u {
        out.color = vec4(ghostly(out.color.rgb), out.color.a);
    }
#endif
    out.color.a -= relief_line;
    return out;
}
