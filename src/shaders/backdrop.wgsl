// The path-traced city matte. The water at its foot shimmers and bright lamps bloom.
#import bevy_pbr::forward_io::VertexOutput
#import bevy_pbr::mesh_view_bindings::globals

@group(2) @binding(0) var matte: texture_2d<f32>;
@group(2) @binding(1) var matte_sampler: sampler;
@group(2) @binding(2) var<uniform> look: vec4<f32>; // x: shoreline (uv.y), y: gain, z: highlight lift, w: 1 = inked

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

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let t = globals.time;
    var uv = in.uv;
    let d = max(uv.y - look.x, 0.0);
    let k = smoothstep(0.0, 0.02, d);
    uv.x += k * (sin(uv.y * 620.0 + t * 1.7) * 0.0007 + sin(uv.y * 270.0 - t * 1.1 + uv.x * 40.0) * 0.0011) * (0.4 + d * 6.0);
    uv.y += k * sin(uv.x * 190.0 + t * 1.3) * 0.0008;
    let c = textureSample(matte, matte_sampler, uv).rgb;
    if look.w > 0.5 {
        return vec4(inked(c, uv), 1.0);
    }
    let peak = max(c.r, max(c.g, c.b));
    let hdr = c * look.y * (1.0 + look.z * pow(peak, 6.0));
    return vec4(hdr, 1.0);
}
