struct BlurParams {
	texel_size: vec2<f32>,
	sigma: f32,
	_pad: f32,
};

struct VsOut {
	@builtin(position) position: vec4<f32>,
	@location(0) uv: vec2<f32>,
};

@group(0) @binding(0) var<uniform> params: BlurParams;
@group(0) @binding(1) var input_tex: texture_2d<f32>;
@group(0) @binding(2) var input_smp: sampler;

const GAUSS_RADIUS: i32 = 9;

fn gaussian_weight(x: f32, sigma: f32) -> f32 {
	let inv_two_sigma2 = 1.0 / (2.0 * sigma * sigma);
	return exp(-(x * x) * inv_two_sigma2);
}

fn sample_gaussian(uv: vec2<f32>, direction: vec2<f32>) -> vec4<f32> {
	var color_sum = vec4<f32>(0.0);
	var weight_sum = 0.0;

	var i = -GAUSS_RADIUS;
	loop {
		if (i > GAUSS_RADIUS) {
			break;
		}

		let offset = direction * params.texel_size * f32(i);
		let w = gaussian_weight(f32(i), params.sigma);
		color_sum += textureSample(input_tex, input_smp, uv + offset) * w;
		weight_sum += w;

		continuing {
			i = i + 1;
		}
	}

	return color_sum / weight_sum;
}

@vertex
fn fullscreen_vs(@builtin(vertex_index) vertex_index: u32) -> VsOut {
	var out: VsOut;

	let x = f32((vertex_index << 1u) & 2u);
	let y = f32(vertex_index & 2u);

	out.uv = vec2<f32>(x, 1.0 - y);
	out.position = vec4<f32>(vec2<f32>(x, y) * 2.0 - 1.0, 0.0, 1.0);

	return out;
}

@fragment
fn blur_horizontal_fs(in: VsOut) -> @location(0) vec4<f32> {
	return sample_gaussian(in.uv, vec2<f32>(1.0, 0.0));
}

@fragment
fn blur_vertical_fs(in: VsOut) -> @location(0) vec4<f32> {
	return sample_gaussian(in.uv, vec2<f32>(0.0, 1.0));
}
