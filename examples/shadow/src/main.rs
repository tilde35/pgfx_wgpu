/*
 * Shadow mapping example based on the `wgpu` example: https://github.com/gfx-rs/wgpu/blob/v29/examples/features/src/shadow/mod.rs
 */
use std::{f32::consts, ops::Range};
use pgfx::{ascii::AsciiText, *};
use pgfx_wgpu::{DeviceFeatures, Wgpu, wgpu, winit};

const MAX_LIGHTS: usize = 10;
const SHADOW_MAP_DIM: u32 = 512;

vertex_struct!(
    struct Vertex {
        pos: [i8; 4],
        normal: [i8; 4],
    }
);
fn vertex(pos: [i8; 3], nor: [i8; 3]) -> Vertex {
    Vertex {
        pos: [pos[0], pos[1], pos[2], 1],
        normal: [nor[0], nor[1], nor[2], 0],
    }
}

fn create_cube() -> (Vec<Vertex>, Vec<u16>) {
    let vertex_data = [
        // top (0, 0, 1)
        vertex([-1, -1, 1], [0, 0, 1]),
        vertex([1, -1, 1], [0, 0, 1]),
        vertex([1, 1, 1], [0, 0, 1]),
        vertex([-1, 1, 1], [0, 0, 1]),
        // bottom (0, 0, -1)
        vertex([-1, 1, -1], [0, 0, -1]),
        vertex([1, 1, -1], [0, 0, -1]),
        vertex([1, -1, -1], [0, 0, -1]),
        vertex([-1, -1, -1], [0, 0, -1]),
        // right (1, 0, 0)
        vertex([1, -1, -1], [1, 0, 0]),
        vertex([1, 1, -1], [1, 0, 0]),
        vertex([1, 1, 1], [1, 0, 0]),
        vertex([1, -1, 1], [1, 0, 0]),
        // left (-1, 0, 0)
        vertex([-1, -1, 1], [-1, 0, 0]),
        vertex([-1, 1, 1], [-1, 0, 0]),
        vertex([-1, 1, -1], [-1, 0, 0]),
        vertex([-1, -1, -1], [-1, 0, 0]),
        // front (0, 1, 0)
        vertex([1, 1, -1], [0, 1, 0]),
        vertex([-1, 1, -1], [0, 1, 0]),
        vertex([-1, 1, 1], [0, 1, 0]),
        vertex([1, 1, 1], [0, 1, 0]),
        // back (0, -1, 0)
        vertex([1, -1, 1], [0, -1, 0]),
        vertex([-1, -1, 1], [0, -1, 0]),
        vertex([-1, -1, -1], [0, -1, 0]),
        vertex([1, -1, -1], [0, -1, 0]),
    ];

    let index_data: &[u16] = &[
        0, 1, 2, 2, 3, 0, // top
        4, 5, 6, 6, 7, 4, // bottom
        8, 9, 10, 10, 11, 8, // right
        12, 13, 14, 14, 15, 12, // left
        16, 17, 18, 18, 19, 16, // front
        20, 21, 22, 22, 23, 20, // back
    ];

    (vertex_data.to_vec(), index_data.to_vec())
}

fn create_plane(size: i8) -> (Vec<Vertex>, Vec<u16>) {
    let vertex_data = [
        vertex([size, -size, 0], [0, 0, 1]),
        vertex([size, size, 0], [0, 0, 1]),
        vertex([-size, -size, 0], [0, 0, 1]),
        vertex([-size, size, 0], [0, 0, 1]),
    ];

    let index_data: &[u16] = &[0, 1, 2, 2, 1, 3];

    (vertex_data.to_vec(), index_data.to_vec())
}

struct Entity {
    mx_world: glam::Mat4,
    rotation_speed: f32,
    color: LrgbaF32,
    vertex_buf: Stored<Wgpu, Vertex>,
    index_buf: Stored<Wgpu, u16>,
}

struct Light {
    pos: glam::Vec3,
    color: LrgbaF32,
    fov: f32,
    depth: Range<f32>,
    target_view: Stored<Wgpu, Texture<Depth, 2>>,
}

storage_struct!(
    struct LightStorage {
        proj: glam::Mat4,
        pos: glam::Vec4,
        color: LrgbaF32,
    }
);
// Fallback: Uniform struct with a fixed array of LightStorage. Used if storage buffers aren't supported on the target device.
// Realistically only required for WebGL as storage buffers have been supported elsewhere since 2012 (OpenGL 4.3).
uniform_struct!(
    struct LightUniform {
        lights: Array<LightStorage, MAX_LIGHTS>,
    }
);

impl Light {
    fn to_raw(&self) -> LightStorage {
        // All lights face towards the origin
        let view = glam::Mat4::look_at_rh(self.pos, glam::Vec3::ZERO, glam::Vec3::Z);
        let projection = glam::Mat4::perspective_rh(
            self.fov * consts::PI / 180.,
            1.0,
            self.depth.start,
            self.depth.end,
        );
        let view_proj = projection * view;
        LightStorage {
            proj: view_proj,
            pos: self.pos.extend(1.0),
            color: self.color,
        }
    }
}

uniform_struct!(
    struct GlobalUniforms {
        proj: glam::Mat4,
        num_lights: [u32; 4], // 16-byte alignment workaround for a single u32
    }
);

uniform_struct!(
    struct EntityUniforms {
        model: glam::Mat4,
        color: LrgbaF32,
    }
);

fn generate_matrix(aspect_ratio: f32) -> glam::Mat4 {
    let projection = glam::Mat4::perspective_rh(consts::FRAC_PI_4, aspect_ratio, 1.0, 20.0);
    let view = glam::Mat4::look_at_rh(
        glam::vec3(3.0f32, -10.0, 6.0),
        glam::vec3(0f32, 0.0, 0.0),
        glam::Vec3::Z,
    );
    projection * view
}

fn main() {
    // Simplified winit usage: https://github.com/tilde35/winit_single
    let cfg = winit_single::SingleWindow {
        title: "Shadows".into(),
        ..Default::default()
    };
    cfg.init_async(async |win, init| {
        let mut wgpu_cfg = pgfx_wgpu::WgpuInit::new(win.clone());
        wgpu_cfg.optional_features = wgpu::Features::DEPTH_CLIP_CONTROL;
        wgpu_cfg.present_mode = wgpu::PresentMode::AutoNoVsync;
        wgpu_cfg.init_adapter().await?; // Async adapter init is required for WASM (optional for desktop)

        let mut surface = init_surface::<pgfx_wgpu::Wgpu>(wgpu_cfg)?;
        let device = surface.device().clone();

        let supports_storage_resources = device
            .downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::VERTEX_STORAGE)
            && device.limits().max_storage_buffers_per_shader_stage > 0;

        let shader = ProgramRef::new("shadows", include_str!("shader.wgsl"));

        let (cube_vertex_buf, cube_index_buf) = create_cube();
        let cube_vertex_buf = device.load_array(&cube_vertex_buf)?;
        let cube_index_buf = device.load_array(&cube_index_buf)?;

        let (plane_vertex_buf, plane_index_buf) = create_plane(7);
        let plane_vertex_buf = device.load_array(&plane_vertex_buf)?;
        let plane_index_buf = device.load_array(&plane_index_buf)?;

        struct CubeDesc {
            offset: glam::Vec3,
            angle: f32,
            scale: f32,
            rotation: f32,
        }
        let cube_descs = [
            CubeDesc {
                offset: glam::vec3(-2.0, -2.0, 2.0),
                angle: 10.0,
                scale: 0.7,
                rotation: 0.1,
            },
            CubeDesc {
                offset: glam::vec3(2.0, -2.0, 2.0),
                angle: 50.0,
                scale: 1.3,
                rotation: 0.2,
            },
            CubeDesc {
                offset: glam::vec3(-2.0, 2.0, 2.0),
                angle: 140.0,
                scale: 1.1,
                rotation: 0.3,
            },
            CubeDesc {
                offset: glam::vec3(2.0, 2.0, 2.0),
                angle: 210.0,
                scale: 0.9,
                rotation: 0.4,
            },
        ];

        let mut entities = vec![{
            Entity {
                mx_world: glam::Mat4::IDENTITY,
                rotation_speed: 0.0,
                color: LrgbaF32::WHITE,
                vertex_buf: plane_vertex_buf,
                index_buf: plane_index_buf,
            }
        }];
        for cube in cube_descs.iter() {
            let mx_world = glam::Mat4::from_scale_rotation_translation(
                glam::Vec3::splat(cube.scale),
                glam::Quat::from_axis_angle(
                    cube.offset.normalize(),
                    cube.angle * consts::PI / 180.,
                ),
                cube.offset,
            );
            entities.push(Entity {
                mx_world,
                rotation_speed: cube.rotation,
                color: LrgbaF32::GREEN,
                vertex_buf: cube_vertex_buf.clone(),
                index_buf: cube_index_buf.clone(),
            });
        }
        // This will be reloaded each frame, start with an empty buffer
        let entity_uniform_buf = device.load_array(&[] as &[EntityUniforms])?;

        // Create a depth texture for each light's shadow map
        let shadow_map_array = device.load_using(
            &TextureArrayAlloc::new_depth([SHADOW_MAP_DIM; 2], MAX_LIGHTS),
            UsageFlags::RENDER_READ | UsageFlags::RENDER_WRITE,
        )?;

        let mut lights = Vec::new();
        lights.push(Light {
            pos: glam::vec3(7.0, -5.0, 10.0),
            color: [0.5, 1.0, 0.5, 1.0].into(),
            fov: 60.0,
            depth: 1.0..20.0,
            target_view: shadow_map_array.index(0),
        });
        lights.push(Light {
            pos: glam::vec3(-5.0, 7.0, 10.0),
            color: [1.0, 0.5, 0.5, 1.0].into(),
            fov: 45.0,
            depth: 1.0..20.0,
            target_view: shadow_map_array.index(1),
        });
        let mut lights_are_dirty = true;
        // Create a placeholder value for the light storage buffer and convert to generic (untyped) stored data. The
        // actual type will depend on device support. See `lights_are_dirty` handling for details.
        let mut light_storage_buf = device.load(&LightUniform::default())?.into_stored_data();

        // Create the render pipeline
        let shadow_pass = Pipeline::new("render-shadow");
        let forward_pass = Pipeline::new("forward-render");

        // Information overlay setup
        let ascii_render = pgfx_wgpu::create_ascii_render();
        surface.track_fps(true);

        win.request_redraw();

        init.run(move |event_loop, win, event| {
            match event {
                winit::event::Event::WindowEvent {
                    window_id: _,
                    event,
                } => match event {
                    winit::event::WindowEvent::CloseRequested => {
                        event_loop.exit();
                    }
                    winit::event::WindowEvent::RedrawRequested => {
                        let fps = surface.fps();
                        win.request_redraw();

                        let win_dim = win.inner_size();
                        let win_dim = [win_dim.width as f32, win_dim.height as f32];
                        let aspect_ratio = win_dim[0] / win_dim[1];

                        let mut entity_uniforms = Vec::with_capacity(entities.len());
                        for entity in entities.iter_mut() {
                            if entity.rotation_speed != 0.0 {
                                let rotation = glam::Mat4::from_rotation_x(
                                    entity.rotation_speed * consts::PI / 180.,
                                );
                                entity.mx_world *= rotation;
                            }
                            entity_uniforms.push(EntityUniforms {
                                model: entity.mx_world,
                                color: entity.color,
                            });
                        }
                        entity_uniform_buf.reload_array(&entity_uniforms)?;

                        if lights_are_dirty {
                            lights_are_dirty = false;

                            // Dynamically choose between using a storage buffer or a uniform array based on device support.
                            if supports_storage_resources {
                                let light_storage = lights
                                    .iter()
                                    .map(|light| light.to_raw())
                                    .collect::<Vec<_>>();

                                light_storage_buf =
                                    device.load_array(&light_storage)?.into_stored_data();

                                // Increase the texture array size, as needed
                                if shadow_map_array.len() < lights.len() {
                                    // Left blank as the original `wgpu` example excluded it as well.
                                    // Requirements: reset the forward_pass, create a new texture array, re-create light targets
                                    unimplemented!("Not needed for this example");
                                }
                            } else {
                                // Fallback: Fixed-size uniform array.
                                let mut light_storage = LightUniform::default();
                                for (i, light) in lights.iter().enumerate() {
                                    if i >= MAX_LIGHTS {
                                        break;
                                    }
                                    light_storage.lights.data[i] = light.to_raw();
                                }

                                light_storage_buf = device.load(&light_storage)?.into_stored_data();
                            }
                        }

                        let mut frame = surface.begin_frame()?;

                        let target = frame.render_target()?;
                        let depth_target = frame.depth_target()?;

                        // Render the scene from each of the light's perspective into its shadow map
                        for light in lights.iter() {
                            let mut pass = frame.begin_render(&light.target_view).start()?;

                            let uniform = device.load(&GlobalUniforms {
                                proj: light.to_raw().proj,
                                num_lights: [lights.len() as u32, 0, 0, 0],
                            })?;

                            for (i, entity) in entities.iter().enumerate() {
                                pass.run(&shadow_pass)
                                    .input(&entity.vertex_buf)
                                    .input(&entity.index_buf)
                                    .input(&uniform) // Binding 0 (u_globals)
                                    .input(&entity_uniform_buf.index(i)) // Binding 1 (u_entity)
                                    .execute(|cfg| {
                                        // Note: This code is executed only once (during pipeline setup)
                                        // Depth-only, no need for a fragment shader
                                        cfg.load_input(&shader.with_vertex_entry("vs_bake"))?;

                                        // If the device supports it, turn on unclipped depth to improve shadow map precision
                                        let b = cfg.configure_render_pipeline();
                                        if device
                                            .features()
                                            .contains(wgpu::Features::DEPTH_CLIP_CONTROL)
                                        {
                                            b.primitive.unclipped_depth = true;
                                        }

                                        // Improve the shadow map quality by using a depth bias. Without this, the
                                        // shadow maps have severe acne artifacts where surfaces self-shadow due to
                                        // precision issues in the depth buffer.
                                        b.depth_stencil.as_mut().unwrap().bias =
                                            wgpu::DepthBiasState {
                                                constant: 2,
                                                slope_scale: 2.0,
                                                clamp: 0.0,
                                            };

                                        Ok(())
                                    })?;
                            }

                            pass.finish()?;
                        }

                        // Render the scene from the camera's perspective, sampling from the shadow maps
                        {
                            let mut pass = frame
                                .begin_render_with_clear(&target, LrgbaF32::new(0.1, 0.2, 0.3, 1.0))
                                .add(&depth_target)
                                .start()?;

                            let uniform = device.load(&GlobalUniforms {
                                proj: generate_matrix(aspect_ratio),
                                num_lights: [lights.len() as u32, 0, 0, 0],
                            })?;

                            for (i, entity) in entities.iter().enumerate() {
                                pass.run(&forward_pass)
                                    .input(&entity.vertex_buf)
                                    .input(&entity.index_buf)
                                    .input(&uniform) // Binding 0 (u_globals)
                                    .input(&entity_uniform_buf.index(i)) // Binding 1 (u_entity)
                                    .input(&light_storage_buf) // Binding 2 (s_lights or u_lights)
                                    .execute(|cfg| {
                                        // Note: This code is executed only once (during pipeline setup)
                                        cfg.load_input(&shader.with_vertex_entry("vs_main"))?;

                                        // Select the fragment shader based on whether the device supports storage buffers
                                        if supports_storage_resources {
                                            cfg.load_input(&shader.with_fragment_entry("fs_main"))?;
                                        } else {
                                            cfg.load_input(
                                                &shader
                                                    .with_fragment_entry("fs_main_without_storage"),
                                            )?;
                                        }

                                        let compare_sampler =
                                            pgfx_wgpu::WgpuSampler::linear_clamp()
                                                .with_comparison(wgpu::CompareFunction::LessEqual);

                                        // Shadow map texture array and sampler
                                        cfg.input(&shadow_map_array)?; // Binding 3 (t_shadow)
                                        cfg.load_input(&compare_sampler)?; // Binding 4 (sampler_shadow)

                                        Ok(())
                                    })?;
                            }

                            // Render the informational ASCII overlay
                            {
                                let light_fmt = if supports_storage_resources {
                                    "storage buffer"
                                } else {
                                    "uniform array"
                                };
                                let mut txt = AsciiText::new();
                                txt.set_placement_bottom_left();
                                txt.set_offset([4.0, 4.0]);
                                txt.set_color(LrgbaF32::BLACK);
                                txt.push_str(&format!("Shadow Shader ({light_fmt}): FPS: {fps}"));
                                ascii_render.render(&mut pass, win_dim, &txt)?;
                            }

                            pass.finish()?;
                        }

                        frame.finish()?;
                    }
                    _ => {}
                },
                _ => {}
            }
            Ok(())
        })
    });
}
