// The city matte as a print. The water at its foot shimmers.
#import bevy_pbr::forward_io::VertexOutput
#import bevy_pbr::mesh_view_bindings::globals

@group(2) @binding(0) var matte: texture_2d<f32>;
@group(2) @binding(1) var matte_sampler: sampler;
@group(2) @binding(2) var<uniform> look: vec4<f32>; // x: shoreline (uv.y), y: how much colour the city has back, 0..1

// Poster colours with engraved lines that follow the light, like a printed sky.
fn inked(c: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    let s = sqrt(c);
    let l = max(dot(s, vec3(0.30, 0.55, 0.15)), 0.001);
    let steps = 6.0;
    let wave = uv.y * 105.0 + sin(uv.x * 9.0) * 1.6 + sin(uv.x * 23.0 + 1.0) * 0.5;
    let groove = abs(fract(wave) - 0.5) * 2.0;
    let q = floor(l * steps + 0.25 + 0.5 * smoothstep(0.35, 0.65, groove)) / steps + 0.04;
    var o = s / l * q;
    o = mix(vec3(dot(o, vec3(0.30, 0.55, 0.15))), o, 1.22) * vec3(1.10, 1.0, 0.98) + vec3(0.045, 0.015, 0.035);
    return clamp(o * o, vec3(0.0), vec3(1.0));
}

fn blot(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let h = vec2(127.1, 311.7);
    let a = fract(sin(dot(i, h)) * 43758.5);
    let b = fract(sin(dot(i + vec2(1.0, 0.0), h)) * 43758.5);
    let c = fract(sin(dot(i + vec2(0.0, 1.0), h)) * 43758.5);
    let d = fract(sin(dot(i + vec2(1.0, 1.0), h)) * 43758.5);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// A city that lost its ink is a pencil drawing on pale paper. Colour soaks back in, in blots.
fn faded(c: vec3<f32>, uv: vec2<f32>, got: f32) -> vec3<f32> {
    let p = uv * vec2(9.0, 4.0);
    let n = blot(p) * 0.55 + blot(p * 2.7 + 5.0) * 0.30 + blot(p * 8.0) * 0.15;
    // Most of the noise lies between 0.25 and 0.75: this makes `got` about the coloured share.
    let level = 0.27 + 0.52 * got - 0.35 * (1.0 - smoothstep(0.0, 0.08, got)) + 0.3 * smoothstep(0.85, 1.0, got);
    let soak = smoothstep(n - 0.05, n + 0.05, level);
    let grey = pow(dot(c, vec3(0.30, 0.55, 0.15)), 0.75);
    let paper = mix(vec3(0.16, 0.15, 0.19), vec3(0.86, 0.82, 0.76), grey);
    // Wet edges are darker, like watercolour.
    let rim = 1.0 - 0.28 * soak * (1.0 - soak) * 4.0;
    return mix(paper, c, soak) * rim;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let t = globals.time;
    var uv = in.uv;
    let d = max(uv.y - look.x, 0.0);
    let k = smoothstep(0.0, 0.02, d);
    uv.x += k * (sin(uv.y * 620.0 + t * 1.7) * 0.0007 + sin(uv.y * 270.0 - t * 1.1 + uv.x * 40.0) * 0.0011) * (0.4 + d * 6.0);
    uv.y += k * sin(uv.x * 190.0 + t * 1.3) * 0.0008;
    let c = textureSample(matte, matte_sampler, uv).rgb;
    return vec4(faded(inked(c, uv), uv, look.y), 1.0);
}
