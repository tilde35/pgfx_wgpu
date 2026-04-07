struct DofParams {
    // World-space distance to the focal plane.
    focus_distance: f32,
    // Half-width of the fully-in-focus zone around the focal plane.
    focus_range: f32,
    // Camera near clip distance.
    near_plane: f32,
    // Camera far clip distance.
    far_plane: f32,
};

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@group(0) @binding(0) var sharp_tex:  texture_2d<f32>;
@group(0) @binding(1) var tex_sampler: sampler;
@group(0) @binding(2) var depth_tex:  texture_depth_2d;
@group(0) @binding(3) var blur_tex:   texture_2d<f32>;
@group(0) @binding(4) var<uniform> params: DofParams;

// Reconstruct linear (view-space) depth from the non-linear NDC depth value
// written by a standard perspective projection.
fn linearize_depth(ndc_depth: f32) -> f32 {
    let n = params.near_plane;
    let f = params.far_plane;
    return (n * f) / (f - ndc_depth * (f - n));
}

// Compute a circle-of-confusion factor in [0, 1].
//   0 = perfectly in focus
//   1 = maximally blurred
fn compute_coc(linear_depth: f32) -> f32 {
    let dist = abs(linear_depth - params.focus_distance);
    // Soft inner edge: start blurring after leaving the in-focus zone.
    let blur_start = params.focus_range;
    // Full blur is reached one focus_range beyond the in-focus boundary.
    let blur_end   = params.focus_range * 2.0;
    return smoothstep(blur_start, blur_end, dist);
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    // Approximate sRGB conversion (gamma 2.2) for better visual quality of the blur.
    return pow(c, vec3<f32>(1.0 / 2.2));
}

// Fullscreen-triangle vertex shader
@vertex
fn main_vs(@builtin(vertex_index) vertex_index: u32) -> VsOut {
    var out: VsOut;
    let x = f32((vertex_index << 1u) & 2u);
    let y = f32(vertex_index & 2u);
    out.uv       = vec2<f32>(x, 1.0 - y);
    out.position = vec4<f32>(vec2<f32>(x, y) * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

@fragment
fn main_fs(in: VsOut) -> @location(0) vec4<f32> {
    let sharp   = textureSample(sharp_tex, tex_sampler, in.uv);
    let blurred = textureSample(blur_tex,  tex_sampler, in.uv);

    // Read the raw depth for this pixel (integer texel coordinates).
    let texel     = vec2<i32>(i32(in.position.x), i32(in.position.y));
    let raw_depth = textureLoad(depth_tex, texel, 0);

    let linear_depth = linearize_depth(raw_depth);
    let coc          = compute_coc(linear_depth);

    let result = mix(sharp, blurred, coc);

    return vec4<f32>(linear_to_srgb(result.rgb), result.a);
}
