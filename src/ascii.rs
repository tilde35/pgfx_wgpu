use crate::Wgpu;

/// Creates a simple AsciiRender that can be used to render text using a font texture.
///
/// See `pgfx::ascii::AsciiRender` in the `pgfx` crate for more details on how to use the returned `AsciiRender`.
pub fn create_ascii_render() -> pgfx::ascii::AsciiRender<Wgpu> {
    let ascii_wgsl = r"
struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@group(0) @binding(0)
var font_texture: texture_2d<f32>;

@group(0) @binding(1)
var font_sampler: sampler;

@vertex
fn main_vs(
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
) -> VertexOutput {
    var out: VertexOutput;
    out.position = vec4<f32>(pos, 0.0, 1.0);
    out.uv = uv;
    out.color = color;
    return out;
}

@fragment
fn main_fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let alpha = textureSample(font_texture, font_sampler, in.uv).r;
    let out_alpha = in.color.a * alpha;
    if (out_alpha < 0.05) {
        discard;
    }
    return vec4<f32>(in.color.rgb, out_alpha);
}
    ";

    let shader = pgfx::ProgramRef::new("ascii.wgsl", ascii_wgsl);

    pgfx::ascii::AsciiRender::new(
        shader.with_vertex_entry("main_vs"),
        shader.with_fragment_entry("main_fs"),
    )
}
