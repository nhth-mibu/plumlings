// The path-traced city matte. The water at its foot shimmers and bright lamps bloom.
#import bevy_pbr::forward_io::VertexOutput
#import bevy_pbr::mesh_view_bindings::globals

@group(2) @binding(0) var matte: texture_2d<f32>;
@group(2) @binding(1) var matte_sampler: sampler;
@group(2) @binding(2) var<uniform> look: vec4<f32>; // x: shoreline (uv.y), y: gain, z: highlight lift

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let t = globals.time;
    var uv = in.uv;
    let d = max(uv.y - look.x, 0.0);
    let k = smoothstep(0.0, 0.02, d);
    uv.x += k * (sin(uv.y * 620.0 + t * 1.7) * 0.0007 + sin(uv.y * 270.0 - t * 1.1 + uv.x * 40.0) * 0.0011) * (0.4 + d * 6.0);
    uv.y += k * sin(uv.x * 190.0 + t * 1.3) * 0.0008;
    let c = textureSample(matte, matte_sampler, uv).rgb;
    let peak = max(c.r, max(c.g, c.b));
    let hdr = c * look.y * (1.0 + look.z * pow(peak, 6.0));
    return vec4(hdr, 1.0);
}
