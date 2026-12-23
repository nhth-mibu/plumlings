// Water and lava: rippled pools that spill over the front edge as falls.
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::globals,
}

@group(2) @binding(100) var<uniform> liquid: vec4<f32>; // x: 1 = lava, y: fade depth
@group(2) @binding(101) var library: texture_2d_array<f32>;
@group(2) @binding(102) var library_sampler: sampler;

fn tex(layer: i32, uv: vec2<f32>) -> vec3<f32> {
    return textureSample(library, library_sampler, uv, layer).rgb;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let p = in.world_position.xyz;
    let t = globals.time;
    let fall = smoothstep(0.3, 0.8, abs(in.world_normal.z));
    let fade = smoothstep(-liquid.y, -liquid.y * 0.35, p.y);
    // The pool and the fall are sampled separately so the texture gradients stay continuous.
    let q = p.xz * 0.22;
    let a1 = tex(17, q + vec2(t * 0.020, t * 0.013));
    let a2 = tex(17, q * 2.3 + vec2(-t * 0.031, t * 0.022));
    let f = vec2(p.x * 0.30, p.y * 0.075);
    let b1 = tex(26, f + vec2(0.0, t * 0.17));
    let b2 = tex(26, f * vec2(2.1, 1.6) + vec2(0.37, t * 0.29));
    if liquid.x > 0.5 {
        let c1 = tex(18, p.xz * 0.16 + vec2(t * 0.010, t * 0.006));
        let c2 = tex(18, p.xz * 0.37 + vec2(-t * 0.008, t * 0.012));
        let d1 = tex(18, vec2(p.x * 0.22, p.y * 0.085 + t * 0.045));
        let d2 = tex(26, vec2(p.x * 0.35, p.y * 0.06 + t * 0.075));
        let crust = mix(c1.z * 0.6 + c2.z * 0.4, d1.z * 0.55 + d2.z * 0.45, fall);
        let heat = 1.12 - smoothstep(0.22, 0.62, crust);
        let pulse = 0.85 + 0.15 * sin(t * 1.3 + p.x * 0.6);
        let hot = mix(vec3(2.6, 0.16, 0.01), vec3(13.0, 4.2, 0.55), heat * heat);
        pbr.material.base_color = vec4(vec3(0.035, 0.022, 0.02), fade);
        pbr.material.perceptual_roughness = 0.8;
        pbr.material.emissive = vec4(hot * heat * pulse * fade, 1.0);
        let tilt = mix(c1.xy, d1.xy, fall) * 2.0 - 1.0;
        pbr.N = normalize(pbr.N + vec3(tilt.x, tilt.y * fall, tilt.y * (1.0 - fall)) * 0.6);
    } else {
        let r = (a1.xy + a2.xy - 1.0);
        let s = (b1.xy + b2.xy - 1.0);
        pbr.N = normalize(pbr.N + mix(vec3(r.x, 0.0, r.y) * 0.35, vec3(s.x * 0.8, s.y * 0.15, 0.0), fall));
        let streak = b1.z * 0.55 + b2.z * 0.45;
        let foam_fall = smoothstep(0.45, 0.78, streak) * (0.55 + 0.45 * (1.0 - smoothstep(-4.0, 0.0, p.y)));
        let foam_pool = smoothstep(0.70, 0.86, a1.z * 0.5 + a2.z * 0.5) * 0.35 + smoothstep(0.85, 1.18, abs(p.z)) * 0.35 * a2.z;
        let foam = mix(foam_pool, foam_fall, fall);
        let deep = pbr.material.base_color.rgb;
        pbr.material.base_color = vec4(mix(deep, vec3(0.86, 0.94, 0.98), foam), mix(0.80, 0.97, foam) * fade);
        pbr.material.perceptual_roughness = mix(0.06, 0.75, foam);
    }
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
