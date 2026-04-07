struct SceneUniforms {
	view_proj: mat4x4<f32>,
};

struct VsOut {
	@builtin(position) position: vec4<f32>,
	@location(0) normal: vec3<f32>,
	@location(1) color: vec4<f32>,
};

@group(0)
@binding(0)
var<uniform> u_scene: SceneUniforms;

@vertex
fn main_vs(
	@location(0) position: vec3<f32>,
	@location(1) normal: vec3<f32>,
	@location(2) color: vec4<f32>,
) -> VsOut {
	var out: VsOut;
	out.position = u_scene.view_proj * vec4<f32>(position, 1.0);
	out.normal = normalize(normal);
	out.color = color;
	return out;
}

@fragment
fn main_fs(in: VsOut) -> @location(0) vec4<f32> {
	let light_dir = normalize(vec3<f32>(0.5, 1.0, 0.25));
	let ndotl = max(dot(in.normal, light_dir), 0.0);
	let ambient = 0.2;
	let lit = ambient + ndotl * 0.5;
	return vec4<f32>(in.color.rgb * lit, in.color.a);
}
