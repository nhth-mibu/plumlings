// Adds the baked surface library to Bevy's standard PBR shading.
// Textures are projected along three axes in the mesh's own space (uv + uv_b.x carry the local
// position), so sculpted shapes need no unwrapping and nothing swims when a figure moves.
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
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
}

@group(2) @binding(100) var<uniform> detail: Detail;
@group(2) @binding(101) var library: texture_2d_array<f32>;
@group(2) @binding(102) var library_sampler: sampler;

const RELIEF: i32 = 14;

struct Surface { color: vec3<f32>, bump: vec3<f32>, height: f32 }

fn plane(layer: i32, uv: vec2<f32>) -> vec3<f32> {
    let c = textureSample(library, library_sampler, uv, layer).rgb;
    return c * c;
}

fn relief(layer: i32, uv: vec2<f32>) -> vec3<f32> {
    let r = textureSample(library, library_sampler, uv, layer + RELIEF).rgb;
    return vec3(r.xy * 2.0 - 1.0, r.z);
}

fn triplanar(layer: i32, p: vec3<f32>, n: vec3<f32>) -> Surface {
    var w = pow(abs(n), vec3(5.0));
    w = w / (w.x + w.y + w.z);
    let rx = relief(layer, p.zy);
    let ry = relief(layer, p.xz);
    let rz = relief(layer, p.xy);
    var s: Surface;
    s.color = plane(layer, p.zy) * w.x + plane(layer, p.xz) * w.y + plane(layer, p.xy) * w.z;
    s.bump = vec3(0.0, rx.y, rx.x) * w.x + vec3(ry.x, 0.0, ry.y) * w.y + vec3(rz.x, rz.y, 0.0) * w.z;
    s.height = rx.z * w.x + ry.z * w.y + rz.z * w.z;
    return s;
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
        let ll = max(length(ln), 1e-12);
        let wl = max(length(wn), 1e-12);
        let n = pbr.N;
        // world -> local for the smooth normal, using the dual basis of (wx, wy, wn)
        let nl = normalize(lx * dot(cross(wy, wn), n) / (wl * wl) + ly * dot(cross(wn, wx), n) / (wl * wl)
            + ln / ll * dot(wn, n) / wl * sqrt(ll / wl));
        let p = local * detail.layers.z;
        var s = triplanar(i32(detail.layers.x), p, nl);
        var rough = mix(detail.surf.x, detail.surf.y, s.height);
        let broad = relief(3, local.xy * detail.layers.z * 0.13 + local.z * 0.05).z;
        if detail.layers.y >= 0.0 {
            // A second, larger and offset copy takes over in patches, so stones never line up.
            let far = triplanar(i32(detail.layers.x), vec3(p.y, -p.x, p.z) * 0.61 + 0.37, vec3(nl.y, -nl.x, nl.z));
            let patch_k = smoothstep(0.44, 0.56, broad + (far.height - s.height) * 0.12);
            s.color = mix(s.color, far.color, patch_k);
            s.bump = mix(s.bump, vec3(-far.bump.y, far.bump.x, far.bump.z), patch_k);
            s.height = mix(s.height, far.height, patch_k);
            // Bedding: faint darker and paler bands, as in a real cutting.
            let bed = relief(4, vec2(local.x * 0.012 + local.z * 0.01, local.y * 0.17 + broad * 0.10)).z;
            s.color *= 0.62 + 0.72 * bed;
            // Ground cover creeps over the edge where the rock is low.
            let cover = in.uv_b.y;
            let t2 = triplanar(i32(detail.layers.y), p * 1.35, nl);
            let k = smoothstep(0.32, 0.62, cover * 1.15 + (0.5 - s.height) * 0.45 * step(0.02, cover));
            s.color = mix(s.color, t2.color, k);
            s.bump = mix(s.bump, t2.bump * 0.8, k);
            s.height = mix(s.height, 1.0, k);
            rough = mix(rough, 0.92, k);
        }
        let gain = detail.surf.w * mix(1.0, 0.72 + 0.56 * broad, step(0.0, detail.layers.y));
        pbr.material.base_color = vec4(pbr.material.base_color.rgb * s.color * gain, pbr.material.base_color.a);
        pbr.material.perceptual_roughness = clamp(rough, 0.05, 1.0);
        let g = s.bump * detail.layers.w;
        let gw = (wx * dot(cross(ly, ln), g) + wy * dot(cross(ln, lx), g)) / (ll * ll) + wn / wl * dot(ln, g) / ll * sqrt(wl / ll);
        pbr.N = normalize(n + (gw - n * dot(n, gw)) / max(sqrt(wl / ll), 1e-6));
        let crack = smoothstep(0.30, 0.02, s.height);
        let beat = 0.65 + 0.35 * sin(globals.time * 0.9 + in.world_position.x * 0.8 + in.world_position.y * 1.7);
        pbr.material.emissive = vec4(pbr.material.emissive.rgb + detail.glow.rgb * crack * beat, pbr.material.emissive.a);
    }
#endif
    // Light bleeding through thin skin: warm lift at grazing angles.
    let rim = pow(1.0 - saturate(dot(pbr.N, pbr.V)), 3.0);
    pbr.material.emissive = vec4(pbr.material.emissive.rgb + pbr.material.base_color.rgb * vec3(1.0, 0.32, 0.18) * rim * detail.glow.w, pbr.material.emissive.a);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
