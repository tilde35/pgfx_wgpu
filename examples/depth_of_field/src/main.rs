mod scene_builder;

use pgfx::*;
use pgfx_wgpu::winit;

fn main() {
    // Simplified winit usage: https://github.com/tilde35/winit_single
    let cfg = winit_single::SingleWindow {
        title: "Depth of Field".into(),
        ..Default::default()
    };
    cfg.init_async(async |win, init| {
        let mut wgpu_cfg = pgfx_wgpu::WgpuInit::new(win.clone());
        wgpu_cfg.srgb_swapchain = false; // Disable automatic sRGB conversion (not working in WASM, handled in shader instead)
        wgpu_cfg.init_adapter().await?; // Async adapter init is required for WASM (optional for desktop)

        let mut surface = init_surface::<pgfx_wgpu::Wgpu>(wgpu_cfg)?;
        let device = surface.device().clone();

        fastrand::seed(834958739);

        // Load the scene
        let s = scene_builder::build_scene();
        let scene_vbuf = device.load_array(&s.vertexes)?;
        let scene_ibuf = device.load_array(&s.indexes)?;

        // Create the pipelines
        // Pipelines are effectively a cache of the compiled content needed for executing GPU commands. They start empty and are
        // populated when the pipeline first runs.
        let render_pipeline = Pipeline::new("render-scene");
        let blur_horz = Pipeline::new("blur-horz");
        let blur_vert = Pipeline::new("blur-vert");
        let render_final = Pipeline::new("render-final");

        // Camera setup
        let mut camera_pos = glam::Vec3::default(); // Placeholder, actual position will be set in the render loop
        let camera_center = glam::vec3(0.0, 0.0, 0.0);
        let camera_near = 0.1;
        let camera_far = 100.0;

        // Information overlay setup
        let ascii_render = pgfx_wgpu::create_ascii_render();
        surface.track_fps(true);

        let start = web_time::Instant::now();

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

                        let elapsed = start.elapsed().as_secs_f64();

                        // Update camera position
                        let (sin_elapsed, cos_elapsed) = (elapsed * 0.25 + 0.2).sin_cos();
                        camera_pos.x = 4.0 * (cos_elapsed as f32);
                        camera_pos.z = 4.0 * (sin_elapsed as f32);
                        camera_pos.y = 2.0;

                        // Calculate the view-projection matrix for the current frame.
                        let aspect_ratio = win_dim[0] / win_dim[1];
                        let projection = glam::Mat4::perspective_rh(
                            45.0f32.to_radians(),
                            aspect_ratio,
                            camera_near,
                            camera_far,
                        );
                        let view = glam::Mat4::look_at_rh(camera_pos, camera_center, glam::Vec3::Y);
                        let view_proj = projection * view;

                        let mut frame = surface.begin_frame()?;

                        // Create the render targets
                        // Note that the named targets are cached and always have the same dimensions as the swapchain

                        let final_target = frame.render_target()?;

                        let rw_usage = UsageFlags::RENDER_READ
                            | UsageFlags::RENDER_WRITE
                            | UsageFlags::COPY_SRC;
                        // let rw_usage = pgfx_wgpu::WgpuLoadOptions

                        let scene_target =
                            frame.named_target_using::<[UNorm8; 4], _>("scene", rw_usage)?;
                        let scene_depth =
                            frame.named_target_using::<Depth, _>("scene_depth", rw_usage)?;

                        let blur_half =
                            frame.named_target_using::<[UNorm8; 4], _>("blur0", rw_usage)?;
                        let blur_target =
                            frame.named_target_using::<[UNorm8; 4], _>("blur1", rw_usage)?;

                        // Render the scene
                        {
                            let sky_color = LrgbaF32::new(0.6, 0.8, 1.0, 1.0);
                            let mut pass = frame
                                .begin_render_with_clear(&scene_target, sky_color)
                                .add(&scene_depth)
                                .start()?;

                            uniform_struct!(
                                pub struct SceneUniforms {
                                    view_proj: glam::Mat4,
                                }
                            );

                            let u = SceneUniforms { view_proj };

                            pass.run(&render_pipeline)
                                .input(&scene_vbuf)
                                .input(&scene_ibuf)
                                .load_input(&u) // Binding 0 (u_scene)
                                .execute(|cfg| {
                                    // Note: This code is executed only once (during pipeline setup)
                                    let shader =
                                        ProgramRef::new("scene.wgsl", include_str!("scene.wgsl"));
                                    cfg.load_input(&shader.with_vertex_entry("main_vs"))?;
                                    cfg.load_input(&shader.with_fragment_entry("main_fs"))?;

                                    cfg.backface_culling(true);

                                    Ok(())
                                })?;

                            pass.finish()?;
                        }

                        // Blur the rendered scene in two passes (horizontal and vertical)
                        {
                            uniform_struct!(
                                struct BlurParams {
                                    texel_size: glam::Vec2,
                                    sigma: f32,
                                    _padding: f32,
                                }
                            );
                            let u = {
                                // Resolution independent blur sampling
                                let aspect_ratio = win_dim[0] / win_dim[1];
                                let dim = [aspect_ratio * 1024.0, 1024.0];
                                BlurParams {
                                    texel_size: glam::vec2(1.0 / dim[0], 1.0 / dim[1]),
                                    sigma: 5.0,
                                    _padding: 0.0,
                                }
                            };

                            let mut pass = frame.begin_render(&blur_half).start()?;
                            pass.run(&blur_horz)
                                .load_input(&u) // Binding 0 (params)
                                .input(&scene_target) // Binding 1 (input_tex)
                                .execute(|cfg| {
                                    // Note: This code is executed only once (during pipeline setup)
                                    let shader =
                                        ProgramRef::new("blur.wgsl", include_str!("blur.wgsl"));
                                    cfg.load_input(&shader.with_vertex_entry("fullscreen_vs"))?;
                                    cfg.load_input(
                                        &shader.with_fragment_entry("blur_horizontal_fs"),
                                    )?;

                                    // Binding 2 (input_smp)
                                    cfg.load_input(&Sampler::linear_clamp())?;

                                    // Shader expects 3 index values (used to build a fullscreen triangle in the vertex shader)
                                    cfg.load_input(&RenderRanges::non_indexed(..3))?;
                                    // Alternative: cfg.load_input(&[0, 1, 2u32])?;

                                    Ok(())
                                })?;
                            pass.finish()?;

                            let mut pass = frame.begin_render(&blur_target).start()?;
                            pass.run(&blur_vert)
                                .load_input(&u) // Binding 0 (params)
                                .input(&blur_half) // Binding 1 (input_tex)
                                .execute(|cfg| {
                                    // Note: This code is executed only once (during pipeline setup)
                                    let shader =
                                        ProgramRef::new("blur.wgsl", include_str!("blur.wgsl"));
                                    cfg.load_input(&shader.with_vertex_entry("fullscreen_vs"))?;
                                    cfg.load_input(
                                        &shader.with_fragment_entry("blur_vertical_fs"),
                                    )?;

                                    // Binding 2 (input_smp)
                                    cfg.load_input(&Sampler::linear_clamp())?;

                                    // Shader expects 3 index values (used to build a fullscreen triangle in the vertex shader)
                                    cfg.load_input(&RenderRanges::non_indexed(..3))?;

                                    Ok(())
                                })?;
                            pass.finish()?;
                        }

                        // Composite the final scene using the blurred image and depth information to create the depth of field effect.
                        {
                            let mut pass = frame.begin_render(&final_target).start()?;

                            uniform_struct!(
                                struct DofParams {
                                    // World-space distance to the focal plane.
                                    focus_distance: f32,
                                    // Half-width of the fully-in-focus zone around the focal plane.
                                    focus_range: f32,
                                    // Camera near clip distance.
                                    near_plane: f32,
                                    // Camera far clip distance.
                                    far_plane: f32,
                                }
                            );
                            let u = DofParams {
                                focus_distance: (camera_pos - camera_center).length(),
                                focus_range: 2.0,
                                near_plane: camera_near,
                                far_plane: camera_far,
                            };

                            pass.run(&render_final)
                                .input(&scene_target) // Binding 0 (sharp_tex)
                                .load_input(&Sampler::linear_clamp()) // Binding 1 (tex_sampler)
                                .input(&scene_depth) // Binding 2 (depth_tex)
                                .input(&blur_target) // Binding 3 (blur_tex)
                                .load_input(&u) // Binding 4 (params)
                                .execute(|cfg| {
                                    // Note: This code is executed only once (during pipeline setup)
                                    let shader = ProgramRef::new(
                                        "depth_of_field.wgsl",
                                        include_str!("depth_of_field.wgsl"),
                                    );
                                    cfg.load_input(&shader.with_vertex_entry("main_vs"))?;
                                    cfg.load_input(&shader.with_fragment_entry("main_fs"))?;

                                    // Shader expects 3 index values (used to build a fullscreen triangle in the vertex shader)
                                    cfg.load_input(&RenderRanges::non_indexed(..3))?;

                                    Ok(())
                                })?;

                            let msg = format!("Depth of Field: {fps} FPS");
                            ascii_render.render_bottom(&mut pass, win_dim, &msg)?;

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
