// Draws the pen lines of the inked look over the finished frame: contours where the surface
// direction (alpha) or the colour changes, with a slight wobble and a looser second stroke.
#import bevy_ui::ui_vertex_output::UiVertexOutput

@group(1) @binding(0) var frame: texture_2d<f32>;
@group(1) @binding(1) var frame_sampler: sampler;

fn at(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(frame, frame_sampler, uv, 0.0);
}

fn contour(uv: vec2<f32>, r: vec2<f32>) -> f32 {
    let a = at(uv + vec2(-r.x, -r.y));
    let b = at(uv + vec2(r.x, -r.y));
    let c = at(uv + vec2(-r.x, r.y));
    let d = at(uv + vec2(r.x, r.y));
    let e = abs(a - d);
    let f = abs(b - c);
    let shape = max(e.a, f.a);
    let tint = max(max(max(e.r, f.r), max(e.g, f.g)), max(e.b, f.b));
    return max(smoothstep(0.10, 0.24, shape), smoothstep(0.24, 0.46, tint) * 0.85);
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(frame));
    let px = size.y / 1080.0;
    let p = in.uv * size / px;
    let wob = vec2(sin(p.y * 0.050) + 0.5 * sin(p.y * 0.13 + p.x * 0.02), cos(p.x * 0.045) + 0.5 * sin(p.x * 0.12 + p.y * 0.03));
    let unit = px / size;
    let base = at(in.uv).rgb;
    let main_line = contour(in.uv + wob * 0.45 * unit, 0.95 * unit);
    let loose = contour(in.uv + (wob * 1.5 + vec2(2.2, -1.7)) * unit, 0.6 * unit);
    let ink = clamp(main_line + loose * 0.22, 0.0, 1.0);
    return vec4(mix(base, vec3(0.012, 0.008, 0.030), ink * 0.94), 1.0);
}
