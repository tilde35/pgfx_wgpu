use crate::{
    ComputePipelineData, RenderPipelineData, Wgpu,
    data::{TextureTargetType, WgpuStoredValue},
    pipeline_parameters::{BindGroupParameter, ParameterSource},
};
use pgfx::*;

pub struct WgpuRenderPassInstance {
    pub(crate) targets: Vec<(StoredData<Wgpu>, RenderTargetClear)>,
    plans: Vec<RenderPlan>,
}
impl WgpuRenderPassInstance {
    pub(crate) fn begin_render_pass<'surface, 'frame>(
        _d: &mut crate::device::WgpuDeviceInstance,
        _surface: &'surface mut crate::surface::WgpuSurfaceInstance,
        _frame: &'frame mut crate::frame::WgpuFrameInstance,
        _nested: NestedPass<'_, Wgpu>,
        targets: Vec<(StoredData<Wgpu>, RenderTargetClear)>,
    ) -> Result<Self, crate::error::WgpuError> {
        assert!(!targets.is_empty());

        Ok(Self {
            targets,
            plans: Vec::new(),
        })
    }

    pub(crate) fn end_render_pass<'surface, 'frame>(
        mut self,
        d: &mut crate::device::WgpuDeviceInstance,
        _surface: &'surface mut crate::surface::WgpuSurfaceInstance,
        frame: &'frame mut crate::frame::WgpuFrameInstance,
        dropped_without_finish: bool,
    ) -> Result<(), crate::error::WgpuError> {
        if dropped_without_finish {
            // Finish not called, do not add the commands
            Ok(())
        } else if let Some(cmd) = frame.command_encoder.as_mut() {
            // Note: Debug groups validation can hide other errors if there is a failure inside the group
            // cmd.push_debug_group("render_pass");
            {
                let targets = self.targets;

                let mut color_attachments = Vec::new();
                let mut depth_stencil_attachment = None;

                for (target, clear) in targets {
                    match d.storage.get(&target) {
                        WgpuStoredValue::SurfaceTexture => {
                            let (_, view) = frame
                                .texture
                                .as_ref()
                                .expect("Expected a surface texture for render target.");

                            Self::add_render_target(
                                &mut color_attachments,
                                &mut depth_stencil_attachment,
                                TextureTargetType::Color,
                                view,
                                clear,
                            )?;
                        }
                        WgpuStoredValue::Texture(t) => {
                            Self::add_render_target(
                                &mut color_attachments,
                                &mut depth_stencil_attachment,
                                t.target_type,
                                &t.view,
                                clear,
                            )?;
                        }
                        WgpuStoredValue::TextureOffset(o) => match d.storage.get(&o.src) {
                            WgpuStoredValue::Texture(t) => {
                                Self::add_render_target(
                                    &mut color_attachments,
                                    &mut depth_stencil_attachment,
                                    t.target_type,
                                    &o.view,
                                    clear,
                                )?;
                            }
                            _ => unreachable!(),
                        },
                        _ => panic!("Expected a surface texture for render target."),
                    }
                }

                let mut rpass = cmd.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &color_attachments,
                    depth_stencil_attachment,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });

                for p in self.plans.drain(..) {
                    let mut index_buffer_len = 0;
                    let mut vertex_buffer_len = 0;
                    let mut instance_buffer_len = 1;

                    rpass.set_pipeline(&p.pipeline);
                    if let Some(g) = &p.bind_group {
                        rpass.set_bind_group(0, &g.bind_group, g.get_offsets());
                    }
                    if let Some((ibuf, index_format, index_count)) = &p.index_buffer {
                        index_buffer_len = *index_count as u32;
                        rpass.set_index_buffer(ibuf.slice(..), *index_format);
                    }
                    for (slot, vbuf, len, is_instance) in p.vertex_buffers.iter() {
                        if *is_instance {
                            instance_buffer_len = *len as u32;
                        } else {
                            vertex_buffer_len = *len as u32;
                        }

                        rpass.set_vertex_buffer(*slot, vbuf.slice(..));
                    }

                    if p.range.is_indexed() {
                        let index_range = p.range.index_range(index_buffer_len);
                        let inst_range = p.range.instance_range(instance_buffer_len);
                        rpass.draw_indexed(
                            index_range.start()..index_range.end(),
                            p.range.vertex_offset(),
                            inst_range.start()..inst_range.end(),
                        );
                    } else if p.vertex_buffers.is_empty() {
                        // No vertex or index buffers. Draw the specified number of instances with a single vertex.
                        match p.range.unbound_vertex_range() {
                            Some(vertex_range) => {
                                let inst_range = p.range.instance_range(instance_buffer_len);
                                rpass.draw(
                                    vertex_range.start()..vertex_range.end(),
                                    inst_range.start()..inst_range.end(),
                                );
                            }
                            None => {
                                // Nothing specified, cannot draw without any constraints
                                let msg = "Render plan is missing vertex/index buffers and has an unbound vertex range.";
                                return Err(crate::WgpuError::GeneralError(msg.into()));
                            }
                        }
                    } else {
                        let vertex_range = p.range.vertex_range(vertex_buffer_len);
                        let inst_range = p.range.instance_range(instance_buffer_len);
                        rpass.draw(
                            vertex_range.start()..vertex_range.end(),
                            inst_range.start()..inst_range.end(),
                        );
                    }
                }

                /*
                rpass.set_pipeline(&self.render_pipeline);
                rpass.set_vertex_buffer(0, self.particle_buffers[(self.frame_num + 1) % 2].slice(..));
                rpass.set_vertex_buffer(1, self.vertices_buffer.slice(..));
                rpass.draw(0..3, 0..NUM_PARTICLES);

                Another example...
                rpass.set_pipeline(&self.pipeline);
                rpass.set_bind_group(0, &self.bind_group, &[]);
                rpass.set_index_buffer(self.index_buf.slice(..), wgpu::IndexFormat::Uint16);
                rpass.set_vertex_buffer(0, self.vertex_buf.slice(..));
                rpass.draw_indexed(0..self.index_count as u32, 0, 0..1);
                // */
            }
            // cmd.pop_debug_group();
            Ok(())
        } else {
            // No command encoder, this means the frame was skipped (ex. occluded window)
            Ok(())
        }
    }

    fn add_render_target<'a>(
        color_attachments: &mut Vec<Option<wgpu::RenderPassColorAttachment<'a>>>,
        depth_stencil_attachment: &mut Option<wgpu::RenderPassDepthStencilAttachment<'a>>,
        tt: TextureTargetType,
        view: &'a wgpu::TextureView,
        clear: RenderTargetClear,
    ) -> Result<(), crate::WgpuError> {
        let is_color = match tt {
            TextureTargetType::None => {
                return Err(crate::error::WgpuError::GeneralError(
                    "Texture is not a valid render target.".into(),
                ));
            }
            TextureTargetType::Color => true,
            TextureTargetType::Depth
            | TextureTargetType::Stencil
            | TextureTargetType::DepthStencil => false,
        };

        if is_color {
            let load_op = match clear {
                RenderTargetClear::Default => wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                RenderTargetClear::None => wgpu::LoadOp::Load,
                RenderTargetClear::Color(lrgba_f32) => wgpu::LoadOp::Clear(wgpu::Color {
                    r: lrgba_f32.r as f64,
                    g: lrgba_f32.g as f64,
                    b: lrgba_f32.b as f64,
                    a: lrgba_f32.a as f64,
                }),
                RenderTargetClear::Depth(_)
                | RenderTargetClear::Stencil(_)
                | RenderTargetClear::DepthStencil(_, _) => {
                    return Err(crate::error::WgpuError::GeneralError(
                        "Depth/stencil clear not supported for surface textures.".into(),
                    ));
                }
            };

            color_attachments.push(Some(wgpu::RenderPassColorAttachment {
                view: view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: load_op,
                    store: wgpu::StoreOp::Store,
                },
            }));
        } else {
            if depth_stencil_attachment.is_some() {
                return Err(crate::error::WgpuError::GeneralError(
                    "Multiple depth/stencil targets not supported.".into(),
                ));
            }

            let (depth_load_op, stencil_load_op) = match clear {
                RenderTargetClear::Default => (wgpu::LoadOp::Clear(1.0), wgpu::LoadOp::Clear(0)),
                RenderTargetClear::None => (wgpu::LoadOp::Load, wgpu::LoadOp::Load),
                RenderTargetClear::Depth(d) => (wgpu::LoadOp::Clear(d), wgpu::LoadOp::Clear(0)),
                RenderTargetClear::Stencil(s) => (wgpu::LoadOp::Clear(1.0), wgpu::LoadOp::Clear(s)),
                RenderTargetClear::DepthStencil(d, s) => {
                    (wgpu::LoadOp::Clear(d), wgpu::LoadOp::Clear(s))
                }
                RenderTargetClear::Color(..) => {
                    return Err(crate::error::WgpuError::GeneralError(
                        "Color clear not supported for depth/stencil textures.".into(),
                    ));
                }
            };

            *depth_stencil_attachment = Some(wgpu::RenderPassDepthStencilAttachment {
                view: view,
                depth_ops: if tt.supports_depth() {
                    Some(wgpu::Operations {
                        load: depth_load_op,
                        store: wgpu::StoreOp::Store,
                    })
                } else {
                    None
                },
                stencil_ops: if tt.supports_stencil() {
                    Some(wgpu::Operations {
                        load: stencil_load_op,
                        store: wgpu::StoreOp::Store,
                    })
                } else {
                    None
                },
            });
        }
        Ok(())
    }

    pub(crate) fn run_render_pipeline<'surface, 'frame>(
        &mut self,
        d: &mut crate::device::WgpuDeviceInstance,
        _surface: &'surface mut crate::surface::WgpuSurfaceInstance,
        _frame: &'frame mut crate::frame::WgpuFrameInstance,
        compiled: &mut crate::pipeline::WgpuCompiledPipeline,
        dyn_params: &[(StoredData<Wgpu>, ParameterAccessMode)],
    ) -> Result<(), crate::error::WgpuError> {
        // Save the render data for execution during `end_render_pass`
        match &compiled.pipeline {
            WgpuCompiledPipelineType::Render {
                pipeline,
                range,
                index_buffer,
                vertex_buffers,
            } => {
                let bind_group = match &compiled.bind_group_layout {
                    Some(bind_group_layout) => Some(BindGroupParameter::create_bind_group(
                        d,
                        dyn_params,
                        &compiled.bind_group_parameters,
                        bind_group_layout,
                    )?),
                    None => None,
                };

                let range = match range {
                    Some(source) => match d.storage.get(source.get_value(dyn_params)) {
                        WgpuStoredValue::RenderRanges(r) => Some(r.clone()),
                        _ => {
                            return Err(crate::error::WgpuError::GeneralError(
                                "Expected render ranges parameter.".into(),
                            ));
                        }
                    },
                    None => None,
                };

                let ibuf = match index_buffer {
                    Some(source) => match d.storage.get(source.get_value(dyn_params)) {
                        WgpuStoredValue::Buffer(b) => match b.buffer_type {
                            crate::data::WgpuBufferType::IndexBufferU16 => {
                                Some((b.buffer.clone(), wgpu::IndexFormat::Uint16, b.len))
                            }
                            crate::data::WgpuBufferType::IndexBufferU32 => {
                                Some((b.buffer.clone(), wgpu::IndexFormat::Uint32, b.len))
                            }
                            _ => {
                                return Err(crate::error::WgpuError::GeneralError(
                                    "Expected index buffer parameter.".into(),
                                ));
                            }
                        },
                        _ => {
                            return Err(crate::error::WgpuError::GeneralError(
                                "Expected index buffer parameter.".into(),
                            ));
                        }
                    },
                    None => None,
                };

                let vbufs = vertex_buffers
                    .iter()
                    .enumerate()
                    .map(
                        |(idx, source)| match d.storage.get(source.get_value(dyn_params)) {
                            WgpuStoredValue::Buffer(b) => match b.buffer_type {
                                crate::data::WgpuBufferType::VertexBuffer => {
                                    Ok((idx as u32, b.buffer.clone(), b.len, false))
                                }
                                crate::data::WgpuBufferType::InstanceBuffer => {
                                    Ok((idx as u32, b.buffer.clone(), b.len, true))
                                }
                                _ => Err(crate::error::WgpuError::GeneralError(
                                    "Expected vertex/instance buffer parameter.".into(),
                                )),
                            },
                            _ => Err(crate::error::WgpuError::GeneralError(
                                "Expected vertex buffer parameter.".into(),
                            )),
                        },
                    )
                    .collect::<Result<Vec<_>, _>>()?;

                let range = match range {
                    Some(r) => {
                        if ibuf.is_some() != r.is_indexed() {
                            return Err(crate::error::WgpuError::GeneralError(
                                "Render ranges parameter does not match index buffer presence."
                                    .into(),
                            ));
                        }
                        r
                    }
                    None => {
                        if ibuf.is_some() {
                            RenderRanges::indexed(.., ..)
                        } else {
                            return Err(crate::error::WgpuError::GeneralError(
                                "Render pipeline is missing index buffer and/or render ranges parameter.".into(),
                            ));
                        }
                    }
                };

                self.plans.push(RenderPlan {
                    pipeline: pipeline.clone(),
                    bind_group,
                    range,
                    index_buffer: ibuf,
                    vertex_buffers: vbufs,
                });
                Ok(())
            }
            WgpuCompiledPipelineType::Compute { .. } => Err(crate::error::WgpuError::GeneralError(
                "Expected a render pipeline.".into(),
            )),
        }
    }
}

struct RenderPlan {
    pipeline: wgpu::RenderPipeline,
    bind_group: Option<WgpuBindGroupWithOffsets>,
    range: RenderRanges,
    index_buffer: Option<(wgpu::Buffer, wgpu::IndexFormat, usize)>,
    vertex_buffers: Vec<(u32, wgpu::Buffer, usize, bool)>,
}

pub struct WgpuBindGroupWithOffsets {
    pub bind_group: wgpu::BindGroup,
    pub buffer_offsets: Vec<u32>,
}
impl WgpuBindGroupWithOffsets {
    fn get_offsets(&self) -> &[u32] {
        &self.buffer_offsets
    }
}

pub struct WgpuComputePassInstance {
    plans: Vec<ComputePlan>,
}
impl WgpuComputePassInstance {
    pub(crate) fn begin_compute_pass<'surface, 'frame, 'nested>(
        _d: &mut crate::device::WgpuDeviceInstance,
        _surface: &'surface mut crate::surface::WgpuSurfaceInstance,
        _frame: &'frame mut crate::frame::WgpuFrameInstance,
        _nested: NestedPass<'nested, Wgpu>,
    ) -> Result<Self, crate::error::WgpuError> {
        Ok(Self { plans: Vec::new() })
    }

    pub(crate) fn end_compute_pass<'surface, 'frame>(
        self,
        _d: &mut crate::device::WgpuDeviceInstance,
        _surface: &'surface mut crate::surface::WgpuSurfaceInstance,
        frame: &'frame mut crate::frame::WgpuFrameInstance,
        dropped_without_finish: bool,
    ) -> Result<(), crate::error::WgpuError> {
        if dropped_without_finish {
            // Finish not called, do not add the commands
            Ok(())
        } else if let Some(cmd) = frame.command_encoder.as_mut() {
            // cmd.push_debug_group("compute_pass");
            {
                let mut cpass = cmd.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("compute_pass"),
                    ..Default::default()
                });

                for p in self.plans {
                    cpass.set_pipeline(&p.pipeline);
                    if let Some(g) = &p.bind_group {
                        cpass.set_bind_group(0, &g.bind_group, g.get_offsets());
                    }
                    cpass.dispatch_workgroups(p.workgroup_x, p.workgroup_y, p.workgroup_z);
                }
            }
            // cmd.pop_debug_group();
            Ok(())
        } else {
            // No command encoder, this means the frame was skipped (ex. occluded window)
            Ok(())
        }
    }

    pub(crate) fn run_compute_pipeline<'surface, 'frame>(
        &mut self,
        d: &mut crate::device::WgpuDeviceInstance,
        _surface: &'surface mut crate::surface::WgpuSurfaceInstance,
        _frame: &'frame mut crate::frame::WgpuFrameInstance,
        compiled: &mut crate::pipeline::WgpuCompiledPipeline,
        dyn_params: &[(StoredData<Wgpu>, ParameterAccessMode)],
    ) -> Result<(), crate::error::WgpuError> {
        // Save the compute data for execution during `end_compute_pass`
        match &compiled.pipeline {
            WgpuCompiledPipelineType::Compute {
                pipeline,
                workgroup,
            } => {
                let bind_group = match &compiled.bind_group_layout {
                    Some(bind_group_layout) => Some(BindGroupParameter::create_bind_group(
                        d,
                        dyn_params,
                        &compiled.bind_group_parameters,
                        bind_group_layout,
                    )?),
                    None => None,
                };

                let workgroup = match d.storage.get(workgroup.get_value(dyn_params)) {
                    WgpuStoredValue::ComputeWorkgroup(w) => w.clone(),
                    _ => {
                        return Err(crate::error::WgpuError::GeneralError(
                            "Expected compute workgroup parameter.".into(),
                        ));
                    }
                };

                self.plans.push(ComputePlan {
                    pipeline: pipeline.clone(),
                    bind_group,
                    workgroup_x: workgroup.x,
                    workgroup_y: workgroup.y,
                    workgroup_z: workgroup.z,
                });
                Ok(())
            }
            WgpuCompiledPipelineType::Render { .. } => Err(crate::error::WgpuError::GeneralError(
                "Expected a compute pipeline.".into(),
            )),
        }
    }
}

struct ComputePlan {
    pipeline: wgpu::ComputePipeline,
    bind_group: Option<WgpuBindGroupWithOffsets>,
    //dispatch: ComputeDispatch,
    workgroup_x: u32,
    workgroup_y: u32,
    workgroup_z: u32,
}

pub(crate) enum WgpuPipelineBuilderInstance {
    Render(RenderPipelineData),
    Compute(ComputePipelineData),
}

pub struct WgpuPipelineBuilder<'ctxt> {
    device: Device<Wgpu>,
    surface: &'ctxt mut <Wgpu as Backend>::SurfaceInstance,
    //frame: &'ctxt mut <Wgpu as Backend>::FrameInstance,
    session: BackendSession<'ctxt, Wgpu>,
    dyn_params: &'ctxt [(StoredData<Wgpu>, ParameterAccessMode)],
    static_params: Vec<(StoredData<Wgpu>, ParameterAccessMode)>,

    // Default parameters:
    frontface_culling: bool,
    backface_culling: bool,
    depth_test_and_write: Option<(bool, bool)>,
    alpha_blending: bool,

    built: Option<WgpuPipelineBuilderInstance>,
}
impl<'ctxt> WgpuPipelineBuilder<'ctxt> {
    #[track_caller]
    fn assert_not_built(&self) {
        if self.built.is_some() {
            panic!("Cannot modify pipeline after it has been built.");
        }
    }
    fn build(&mut self) -> bool {
        if self.built.is_some() {
            return false;
        }

        self.device.internal(|d| match &self.session {
            BackendSession::Compute(c) => {
                let compute_data =
                    ComputePipelineData::new(d, *c, self.dyn_params, &self.static_params);
                self.built = Some(WgpuPipelineBuilderInstance::Compute(compute_data));
            }
            BackendSession::Render(r) => {
                let render_data = RenderPipelineData::new(
                    d,
                    self.surface.surface_format,
                    *r,
                    self.dyn_params,
                    &self.static_params,
                    self.frontface_culling,
                    self.backface_culling,
                    self.depth_test_and_write,
                    self.alpha_blending,
                );
                self.built = Some(WgpuPipelineBuilderInstance::Render(render_data));
            }
        });
        true
    }

    pub fn configure_render_pipeline(&mut self) -> &mut RenderPipelineData {
        self.build();
        match self.built.as_mut().unwrap() {
            WgpuPipelineBuilderInstance::Render(render_data) => render_data,
            _ => panic!("Pipeline is not a render pipeline."),
        }
    }
    pub fn configure_compute_pipeline(&mut self) -> &mut ComputePipelineData {
        self.build();
        match self.built.as_mut().unwrap() {
            WgpuPipelineBuilderInstance::Compute(compute_data) => compute_data,
            _ => panic!("Pipeline is not a compute pipeline."),
        }
    }
}
impl<'ctxt> BackendPipelineBuilder<'ctxt, Wgpu> for WgpuPipelineBuilder<'ctxt> {
    fn internal_new(
        device: Device<Wgpu>,
        surface: &'ctxt mut <Wgpu as Backend>::SurfaceInstance,
        _frame: &'ctxt mut <Wgpu as Backend>::FrameInstance,
        session: BackendSession<'ctxt, Wgpu>,
        dyn_params: &'ctxt [(StoredData<Wgpu>, ParameterAccessMode)],
        _for_code_gen: bool,
    ) -> Result<Self, <Wgpu as Backend>::Error> {
        Ok(Self {
            device,
            surface,
            //frame,
            session,
            dyn_params,
            static_params: Vec::new(),
            // Default parameters:
            frontface_culling: false,
            backface_culling: false,
            depth_test_and_write: None,
            alpha_blending: false,
            built: None,
        })
    }

    fn input_write(
        &mut self,
        input: impl Into<StoredData<Wgpu>>,
    ) -> Result<(), <Wgpu as Backend>::Error> {
        self.assert_not_built();
        let input = input.into();
        self.static_params.push((input, ParameterAccessMode::Write));
        Ok(())
    }

    fn input(
        &mut self,
        input: impl Into<StoredData<Wgpu>>,
    ) -> Result<(), <Wgpu as Backend>::Error> {
        self.assert_not_built();
        let input = input.into();
        self.static_params.push((input, ParameterAccessMode::Read));
        Ok(())
    }

    fn load_input<T: DeviceLoad<Wgpu>>(
        &mut self,
        input: &T,
    ) -> Result<(), <Wgpu as Backend>::Error> {
        self.input(self.device.load(input)?)
    }

    fn load_array_input<T: DeviceLoad<Wgpu>>(
        &mut self,
        input: &[T],
    ) -> Result<(), <Wgpu as Backend>::Error> {
        self.input(self.device.load_array(input)?)
    }

    fn backface_culling(&mut self, enable: bool) -> &mut Self {
        self.assert_not_built();
        self.backface_culling = enable;
        self
    }

    fn frontface_culling(&mut self, enable: bool) -> &mut Self {
        self.assert_not_built();
        self.frontface_culling = enable;
        self
    }

    fn depth_test(&mut self, depth_test: bool, depth_write: bool) -> &mut Self {
        self.assert_not_built();
        self.depth_test_and_write = Some((depth_test, depth_write));
        self
    }

    fn alpha_blending(&mut self, enable: bool) -> &mut Self {
        self.assert_not_built();
        self.alpha_blending = enable;
        self
    }

    fn internal_compile_pipeline(
        mut self,
    ) -> Result<<Wgpu as Backend>::CompiledPipeline, <Wgpu as Backend>::Error> {
        self.build();

        match self.built.take().unwrap() {
            WgpuPipelineBuilderInstance::Render(render_data) => {
                let (
                    compiled,
                    bind_group_layout,
                    bind_group_parameters,
                    range,
                    index_buffer,
                    vertex_buffers,
                ) = self.device.internal(|d| render_data.create_pipeline(d))?;

                Ok(WgpuCompiledPipeline {
                    pipeline: WgpuCompiledPipelineType::Render {
                        pipeline: compiled,
                        range,
                        index_buffer,
                        vertex_buffers,
                    },
                    bind_group_layout,
                    bind_group_parameters,
                })
            }
            WgpuPipelineBuilderInstance::Compute(compute_data) => {
                let (compiled, bind_group_layout, bind_group_parameters, workgroup) =
                    self.device.internal(|d| compute_data.create_pipeline(d))?;

                Ok(WgpuCompiledPipeline {
                    pipeline: WgpuCompiledPipelineType::Compute {
                        pipeline: compiled,
                        workgroup,
                    },
                    bind_group_layout,
                    bind_group_parameters,
                })
            }
        }
    }

    fn internal_generate_sample_code(self) -> (String, Option<<Wgpu as Backend>::Error>) {
        todo!()
    }
}

enum WgpuCompiledPipelineType {
    Render {
        pipeline: wgpu::RenderPipeline,
        range: Option<ParameterSource>,
        index_buffer: Option<ParameterSource>,
        vertex_buffers: Vec<ParameterSource>,
    },
    Compute {
        pipeline: wgpu::ComputePipeline,
        workgroup: ParameterSource,
    },
}

pub struct WgpuCompiledPipeline {
    pipeline: WgpuCompiledPipelineType,
    bind_group_layout: Option<wgpu::BindGroupLayout>,
    bind_group_parameters: Vec<BindGroupParameter>,
    //static_params: Vec<(StoredData<Wgpu>, ParameterAccessMode)>,
}
