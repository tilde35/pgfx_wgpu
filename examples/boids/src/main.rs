/*
 * Boids compute shader example based on the `wgpu` example: https://github.com/gfx-rs/wgpu/blob/v29/examples/features/src/boids/mod.rs
 */
use pgfx::*;
use pgfx_wgpu::winit;

const NUM_PARTICLES: u32 = 1500;
const PARTICLES_PER_GROUP: u32 = 64;

fn main() {
    // Simplified winit usage: https://github.com/tilde35/winit_single
    let cfg = winit_single::SingleWindow {
        title: "Boids".into(),
        ..Default::default()
    };
    cfg.init_async(async |win, init| {
        let mut wgpu_cfg = pgfx_wgpu::WgpuInit::new(win.clone());
        wgpu_cfg.init_adapter().await?; // Async adapter init is required for WASM (optional for desktop)

        let mut surface = init_surface::<pgfx_wgpu::Wgpu>(wgpu_cfg)?;
        let device = surface.device().clone();

        fastrand::seed(834958739);

        // Create the initial boid data with random positions and velocities.
        let mut boids = Vec::new();
        for _ in 0..NUM_PARTICLES {
            boids.push(BoidInstance {
                pos: [fastrand::f32() * 2.0 - 1.0, fastrand::f32() * 2.0 - 1.0],
                vel: [fastrand::f32() * 0.2 - 0.1, fastrand::f32() * 0.2 - 0.1],
            });
        }

        // Load the boid data into two GPU buffers (they will alternate between read/write each frame).
        let usage = UsageFlags::COMPUTE_READ | UsageFlags::COMPUTE_WRITE | UsageFlags::RENDER_READ;
        let partical_buffer0 = device.load_array_using(&boids, usage)?;
        let partical_buffer1 = device.load_array_using(&boids, usage)?;

        // Create the compute and render pipelines for the boid simulation and rendering.
        let compute_pipeline = Pipeline::new("compute-boids");
        let render_pipeline = Pipeline::new("render-boids");

        // Information overlay setup
        let ascii_render = pgfx_wgpu::create_ascii_render();
        surface.track_fps(true);

        let mut frame_nbr = 0u64;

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
                        win.request_redraw();
                        let fps = surface.fps();

                        let mut frame = surface.begin_frame()?;

                        let target = frame.render_target()?;

                        frame_nbr += 1;

                        // Alternate between the two buffers each frame to avoid read/write conflicts.
                        let (read_buffer, write_buffer) = if frame_nbr % 2 == 0 {
                            (&partical_buffer0, &partical_buffer1)
                        } else {
                            (&partical_buffer1, &partical_buffer0)
                        };

                        // Run the compute pass to update the boid positions and velocities based on the simulation parameters.
                        {
                            let mut pass = frame.begin_compute()?;

                            pass.run(&compute_pipeline)
                                .input(read_buffer) // Binding 0 (particlesSrc)
                                .input_write(write_buffer) // Binding 1 (particlesDst)
                                .execute(|cfg| {
                                    // Note: This code is executed only once (during pipeline setup)
                                    cfg.load_input(
                                        &ProgramRef::new(
                                            "compute.wgsl",
                                            include_str!("compute.wgsl"),
                                        )
                                        .with_compute_entry("main"),
                                    )?;

                                    // Binding 2 (params)
                                    cfg.load_input(&SimParams {
                                        delta_t: 0.04,
                                        rule1_distance: 0.1,
                                        rule2_distance: 0.025,
                                        rule3_distance: 0.025,
                                        rule1_scale: 0.02,
                                        rule2_scale: 0.05,
                                        rule3_scale: 0.005,
                                    })?;

                                    cfg.load_input(&ComputeWorkgroup::for_quantity(
                                        NUM_PARTICLES,
                                        PARTICLES_PER_GROUP,
                                    ))?;

                                    Ok(())
                                })?;

                            pass.finish()?;
                        }

                        // Render the boids as triangles on the screen.
                        {
                            let mut pass = frame.begin_render(target).start()?;

                            pass.run(&render_pipeline)
                                .input(read_buffer)
                                .execute(|cfg| {
                                    // Note: This code is executed only once (during pipeline setup)
                                    let shader =
                                        ProgramRef::new("draw.wgsl", include_str!("draw.wgsl"));
                                    cfg.load_input(&shader.with_vertex_entry("main_vs"))?;
                                    cfg.load_input(&shader.with_fragment_entry("main_fs"))?;

                                    // Boid model, applied to each boid instance
                                    cfg.load_array_input(&[
                                        BoidVertex::new([-0.01, -0.02]),
                                        BoidVertex::new([0.01, -0.02]),
                                        BoidVertex::new([0.00, 0.02]),
                                    ])?;
                                    cfg.load_array_input(&[0, 1, 2u32])?;

                                    Ok(())
                                })?;

                            // Render the informational ASCII overlay
                            let win_dim = win.inner_size();
                            let win_dim = [win_dim.width as f32, win_dim.height as f32];
                            let msg = format!(
                                "FPS:\t{fps}\n# Boids:\t{NUM_PARTICLES}\nFrame:\t{frame_nbr}"
                            );
                            ascii_render.render(
                                &mut pass,
                                win_dim,
                                &pgfx::ascii::AsciiText::create(|t| {
                                    t.set_placement_bottom_left()
                                        .set_offset([4.0, 4.0])
                                        .set_tab_width(10)
                                        .set_color([1.0, 1.0, 1.0, 0.9].into())
                                        .push_str(&format!("Boids Compute Shader\n"))
                                        .set_line_font_size(16.0)
                                        .push_str(&msg)
                                }),
                            )?;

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

instance_struct!(
    struct BoidInstance {
        pos: [f32; 2],
        vel: [f32; 2],
    }
);

vertex_struct!(
    struct BoidVertex {
        vertex_pos: [f32; 2],
    }
);
impl BoidVertex {
    pub fn new(vertex_pos: [f32; 2]) -> Self {
        Self { vertex_pos }
    }
}

uniform_struct!(
    struct SimParams {
        delta_t: f32,
        rule1_distance: f32,
        rule2_distance: f32,
        rule3_distance: f32,
        rule1_scale: f32,
        rule2_scale: f32,
        rule3_scale: f32,
    }
);
