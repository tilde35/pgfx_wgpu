use crate::{
    Wgpu, WgpuError,
    data::TextureTargetType,
    device::WgpuDeviceInstance,
    pipeline::{WgpuComputePassInstance, WgpuRenderPassInstance},
    pipeline_parameters::{BindGroupParameter, ParameterSource},
};
use std::num::NonZeroU32;
use pgfx::*;
use wgpu::{BindGroupLayout, RenderPipeline};

#[derive(Debug)]
pub struct RenderPipelineData {
    pub vertex: VertexState,
    pub primitive: wgpu::PrimitiveState,
    pub depth_stencil: Option<wgpu::DepthStencilState>,
    pub multisample: wgpu::MultisampleState,
    pub fragment: FragmentState,
    pub multiview_mask: Option<NonZeroU32>,

    pub index_format: Option<wgpu::IndexFormat>,
    pub bind_group_layouts: Vec<wgpu::BindGroupLayoutEntry>,

    // Parameter data
    pub range_parameter: Option<ParameterSource>,
    pub index_buffer: Option<ParameterSource>,
    pub vertex_buffers: Vec<ParameterSource>,
    pub bind_group_parameters: Vec<BindGroupParameter>,
}
impl RenderPipelineData {
    pub(crate) fn new(
        d: &WgpuDeviceInstance,
        surface_format: wgpu::TextureFormat,
        render_pass: &WgpuRenderPassInstance,
        dyn_params: &[(StoredData<Wgpu>, ParameterAccessMode)],
        static_params: &[(StoredData<Wgpu>, ParameterAccessMode)],
        frontface_culling: bool,
        backface_culling: bool,
        depth_test_and_write: Option<(bool, bool)>,
        alpha_blending: bool,
    ) -> Self {
        let mut data = Self {
            vertex: VertexState {
                shader_module: None,
                compilation_options: PipelineCompilationOptions {
                    constants: Vec::new(),
                    zero_initialize_workgroup_memory: true,
                },
                buffers: Vec::new(),
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: FragmentState {
                shader_module: None,
                compilation_options: PipelineCompilationOptions {
                    constants: Vec::new(),
                    zero_initialize_workgroup_memory: true,
                },
                targets: Vec::new(),
            },
            multiview_mask: None,
            index_format: None,
            bind_group_layouts: Vec::new(),
            range_parameter: None,
            index_buffer: None,
            vertex_buffers: Vec::new(),
            bind_group_parameters: Vec::new(),
        };

        for (t, _clear) in render_pass.targets.iter() {
            match d.storage.get(t) {
                crate::data::WgpuStoredValue::SurfaceTexture => {
                    // Color target
                    data.fragment.targets.push(Some(wgpu::ColorTargetState {
                        format: surface_format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }));
                }
                crate::data::WgpuStoredValue::Texture(t) => {
                    let tt = t.target_type;
                    if tt == TextureTargetType::Color {
                        // Color target
                        data.fragment.targets.push(Some(wgpu::ColorTargetState {
                            format: t.texture.format(),
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        }));
                    } else {
                        // Depth/stencil target
                        data.depth_stencil = Some(wgpu::DepthStencilState {
                            format: t.texture.format(),
                            depth_write_enabled: if tt.supports_depth() {
                                Some(true)
                            } else {
                                None
                            },
                            depth_compare: if tt.supports_depth() {
                                Some(wgpu::CompareFunction::Less)
                            } else {
                                None
                            },
                            stencil: wgpu::StencilState::default(),
                            bias: wgpu::DepthBiasState::default(),
                        });
                    }
                }
                crate::data::WgpuStoredValue::TextureOffset(t) => {
                    let orig = match d.storage.get(&t.src) {
                        crate::data::WgpuStoredValue::Texture(t) => t,
                        _ => unreachable!(),
                    };

                    let tt = orig.target_type;
                    if tt == TextureTargetType::Color {
                        // Color target
                        data.fragment.targets.push(Some(wgpu::ColorTargetState {
                            format: orig.texture.format(),
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        }));
                    } else {
                        // Depth/stencil target
                        data.depth_stencil = Some(wgpu::DepthStencilState {
                            format: orig.texture.format(),
                            depth_write_enabled: if tt.supports_depth() {
                                Some(true)
                            } else {
                                None
                            },
                            depth_compare: if tt.supports_depth() {
                                Some(wgpu::CompareFunction::Less)
                            } else {
                                None
                            },
                            stencil: wgpu::StencilState::default(),
                            bias: wgpu::DepthBiasState::default(),
                        });
                    }
                }
                crate::data::WgpuStoredValue::Sampler(..)
                | crate::data::WgpuStoredValue::Program(..)
                | crate::data::WgpuStoredValue::RenderRanges(..)
                | crate::data::WgpuStoredValue::ComputeWorkgroup(..)
                | crate::data::WgpuStoredValue::Buffer(..)
                | crate::data::WgpuStoredValue::BufferOffset(..) => {
                    // Not a valid target, ignore (will be handled by validation process)
                }
            }
        }

        let dyn_iter = dyn_params
            .iter()
            .enumerate()
            .map(|(idx, (p, _access_mode))| (p, ParameterSource::DynamicParameter(idx)));
        let static_iter = static_params
            .iter()
            .map(|(p, _access_mode)| (p, ParameterSource::StoredValue(p.clone())));

        for (p, source) in dyn_iter.chain(static_iter) {
            match d.storage.get(p) {
                crate::data::WgpuStoredValue::SurfaceTexture => {
                    // Surface textures can't be used as shader parameters, ignore (will be handled by validation process)
                }
                crate::data::WgpuStoredValue::Texture(t) => {
                    // Textures are handled in the bind group parameters
                    let binding = data.bind_group_layouts.len() as u32;
                    data.bind_group_layouts.push(wgpu::BindGroupLayoutEntry {
                        binding,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: t.get_sample_type(true),
                            view_dimension: t.view_dim,
                            multisampled: false,
                        },
                        count: None,
                    });
                    data.bind_group_parameters
                        .push(BindGroupParameter { binding, source });
                }
                crate::data::WgpuStoredValue::TextureOffset(o) => {
                    let sample_type = match d.storage.get(&o.src) {
                        crate::data::WgpuStoredValue::Texture(t) => t.get_sample_type(true),
                        _ => unreachable!(),
                    };

                    let binding = data.bind_group_layouts.len() as u32;
                    data.bind_group_layouts.push(wgpu::BindGroupLayoutEntry {
                        binding,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type,
                            view_dimension: o.view_dim,
                            multisampled: false,
                        },
                        count: None,
                    });
                    data.bind_group_parameters
                        .push(BindGroupParameter { binding, source });
                }
                crate::data::WgpuStoredValue::Sampler(_s, t) => {
                    // Samplers are handled in the bind group parameters
                    let binding = data.bind_group_layouts.len() as u32;
                    data.bind_group_layouts.push(wgpu::BindGroupLayoutEntry {
                        binding,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Sampler(*t),
                        count: None,
                    });
                    data.bind_group_parameters
                        .push(BindGroupParameter { binding, source });
                }
                crate::data::WgpuStoredValue::Program(t, _shader_module, _entry_point) => {
                    let prog = unsafe { p.clone().unchecked_cast() };
                    match t {
                        ProgramType::Vertex => {
                            data.vertex.shader_module = Some(prog);
                        }
                        ProgramType::Fragment => {
                            data.fragment.shader_module = Some(prog);
                        }
                        _ => {
                            // Compute shaders can't be used in render pipelines, ignore (will be handled by validation process)
                        }
                    }
                }
                crate::data::WgpuStoredValue::RenderRanges(_r) => {
                    data.range_parameter = Some(source);
                }
                crate::data::WgpuStoredValue::ComputeWorkgroup(_w) => {
                    // Compute workgroups can't be used in render pipelines, ignore (will be handled by validation process)
                }
                crate::data::WgpuStoredValue::Buffer(b) => {
                    // Configure based on the buffer type
                    data.add_buffer_layout(source, b.buffer_type, &b.struct_layout, false);
                }
                crate::data::WgpuStoredValue::BufferOffset(src, _offset) => {
                    match d.storage.get(&src) {
                        crate::data::WgpuStoredValue::Buffer(b) => {
                            // Configure based on the buffer type
                            data.add_buffer_layout(source, b.buffer_type, &b.struct_layout, true);
                        }
                        _ => unreachable!(),
                    }
                }
            }
        }

        // Assign all vertex buffer attributes sequentially based on the struct layout of the buffer.
        {
            let mut idx = 0;
            for vb in data.vertex.buffers.iter_mut() {
                for a in vb.attributes.iter_mut() {
                    a.shader_location = idx;
                    idx += 1;
                }
            }
        }

        if backface_culling {
            data.primitive.cull_mode = Some(wgpu::Face::Back);
        } else if frontface_culling {
            data.primitive.cull_mode = Some(wgpu::Face::Front);
        }

        if let Some((depth_test, depth_write)) = depth_test_and_write {
            if let Some(ds) = data.depth_stencil.as_mut() {
                ds.depth_write_enabled = Some(depth_write);
                ds.depth_compare = if depth_test {
                    Some(wgpu::CompareFunction::Less)
                } else {
                    Some(wgpu::CompareFunction::Always)
                };
            }
        }

        if alpha_blending {
            for t in data.fragment.targets.iter_mut().filter_map(|t| t.as_mut()) {
                t.blend = Some(wgpu::BlendState::ALPHA_BLENDING);
            }
        }

        data
    }

    fn add_buffer_layout(
        &mut self,
        source: ParameterSource,
        t: crate::data::WgpuBufferType,
        struct_layout: &Option<&'static StructLayout>,
        has_offset: bool,
    ) {
        let data = self;
        match t {
            crate::data::WgpuBufferType::VertexBuffer
            | crate::data::WgpuBufferType::InstanceBuffer => {
                data.vertex_buffers.push(source);

                let struct_layout = match struct_layout {
                    Some(layout) => layout,
                    None => return, // If we don't have a struct layout, we can't configure the vertex buffer, so skip it (will be handled by validation process)
                };

                let mut attributes = Vec::new();
                for f in struct_layout.fields.iter() {
                    // Determine format, skipping if it is unsupported
                    let format = match f.field_type {
                        ValueType::V1(t) => match t {
                            PrimitiveType::Bool => wgpu::VertexFormat::Uint8,
                            PrimitiveType::I8 => wgpu::VertexFormat::Sint8,
                            PrimitiveType::U8 => wgpu::VertexFormat::Uint8,
                            PrimitiveType::I16 => wgpu::VertexFormat::Sint16,
                            PrimitiveType::U16 => wgpu::VertexFormat::Uint16,
                            PrimitiveType::I32 => wgpu::VertexFormat::Sint32,
                            PrimitiveType::U32 => wgpu::VertexFormat::Uint32,
                            PrimitiveType::I64 => return,
                            PrimitiveType::U64 => return,
                            PrimitiveType::F32 => wgpu::VertexFormat::Float32,
                            PrimitiveType::F64 => wgpu::VertexFormat::Float64,
                        },
                        ValueType::V2(t) => match t {
                            PrimitiveType::Bool => wgpu::VertexFormat::Uint8x2,
                            PrimitiveType::I8 => wgpu::VertexFormat::Sint8x2,
                            PrimitiveType::U8 => wgpu::VertexFormat::Uint8x2,
                            PrimitiveType::I16 => wgpu::VertexFormat::Sint16x2,
                            PrimitiveType::U16 => wgpu::VertexFormat::Uint16x2,
                            PrimitiveType::I32 => wgpu::VertexFormat::Sint32x2,
                            PrimitiveType::U32 => wgpu::VertexFormat::Uint32x2,
                            PrimitiveType::I64 => return,
                            PrimitiveType::U64 => return,
                            PrimitiveType::F32 => wgpu::VertexFormat::Float32x2,
                            PrimitiveType::F64 => wgpu::VertexFormat::Float64x2,
                        },
                        ValueType::V3(t) => match t {
                            PrimitiveType::Bool => return,
                            PrimitiveType::I8 => return,
                            PrimitiveType::U8 => return,
                            PrimitiveType::I16 => return,
                            PrimitiveType::U16 => return,
                            PrimitiveType::I32 => wgpu::VertexFormat::Sint32x3,
                            PrimitiveType::U32 => wgpu::VertexFormat::Uint32x3,
                            PrimitiveType::I64 => return,
                            PrimitiveType::U64 => return,
                            PrimitiveType::F32 => wgpu::VertexFormat::Float32x3,
                            PrimitiveType::F64 => wgpu::VertexFormat::Float64x3,
                        },
                        ValueType::V4(t) => match t {
                            PrimitiveType::Bool => wgpu::VertexFormat::Uint8x4,
                            PrimitiveType::I8 => wgpu::VertexFormat::Sint8x4,
                            PrimitiveType::U8 => wgpu::VertexFormat::Uint8x4,
                            PrimitiveType::I16 => wgpu::VertexFormat::Sint16x4,
                            PrimitiveType::U16 => wgpu::VertexFormat::Uint16x4,
                            PrimitiveType::I32 => wgpu::VertexFormat::Sint32x4,
                            PrimitiveType::U32 => wgpu::VertexFormat::Uint32x4,
                            PrimitiveType::I64 => return,
                            PrimitiveType::U64 => return,
                            PrimitiveType::F32 => wgpu::VertexFormat::Float32x4,
                            PrimitiveType::F64 => wgpu::VertexFormat::Float64x4,
                        },
                        ValueType::M2x2(_t) => return,
                        ValueType::M3x3(_t) => return,
                        ValueType::M4x4(_t) => return,
                        ValueType::Custom(_c) => return,
                    };
                    attributes.push(wgpu::VertexAttribute {
                        offset: f.offset as wgpu::BufferAddress,
                        shader_location: 0, // Placeholder, will be assigned sequentially later
                        format,
                    });
                }
                data.vertex.buffers.push(VertexBufferLayout {
                    array_stride: struct_layout.size as u64,
                    step_mode: if t == crate::data::WgpuBufferType::VertexBuffer {
                        wgpu::VertexStepMode::Vertex
                    } else {
                        wgpu::VertexStepMode::Instance
                    },
                    attributes,
                });
            }
            crate::data::WgpuBufferType::IndexBufferU16 => {
                data.index_buffer = Some(source);
                data.index_format = Some(wgpu::IndexFormat::Uint16);
            }
            crate::data::WgpuBufferType::IndexBufferU32 => {
                data.index_buffer = Some(source);
                data.index_format = Some(wgpu::IndexFormat::Uint32);
            }
            crate::data::WgpuBufferType::UniformBuffer => {
                let struct_layout = match struct_layout {
                    Some(layout) => layout,
                    None => return, // If we don't have a struct layout, we can't configure the vertex buffer, so skip it (will be handled by validation process)
                };

                // Uniform buffers go into the bind groups
                let binding = data.bind_group_layouts.len() as u32;
                data.bind_group_layouts.push(wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: has_offset,
                        min_binding_size: wgpu::BufferSize::new(struct_layout.size as u64),
                    },
                    count: None,
                });
                data.bind_group_parameters
                    .push(BindGroupParameter { binding, source });
            }
            crate::data::WgpuBufferType::StorageBuffer => {
                let struct_layout = match struct_layout {
                    Some(layout) => layout,
                    None => return, // If we don't have a struct layout, we can't configure the vertex buffer, so skip it (will be handled by validation process)
                };

                // Storage buffers go into the bind groups
                let binding = data.bind_group_layouts.len() as u32;
                data.bind_group_layouts.push(wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: has_offset,
                        min_binding_size: wgpu::BufferSize::new(struct_layout.size as u64),
                    },
                    count: None,
                });
                data.bind_group_parameters
                    .push(BindGroupParameter { binding, source });
            }
        }
    }

    pub(crate) fn create_pipeline(
        self,
        d: &WgpuDeviceInstance,
    ) -> Result<
        (
            RenderPipeline,
            Option<BindGroupLayout>,
            Vec<BindGroupParameter>,
            Option<ParameterSource>,
            Option<ParameterSource>,
            Vec<ParameterSource>,
        ),
        WgpuError,
    > {
        let vertex_buffers = self.vertex.create_buffer_layouts();
        let vertex_constants = self.vertex.compilation_options.create_constants_slice();
        let fragment_constants = self.fragment.compilation_options.create_constants_slice();

        let (bind_group_layout, pipeline_layout) = if !self.bind_group_layouts.is_empty() {
            let bind_group_layout =
                d.device
                    .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                        label: None,
                        entries: &self.bind_group_layouts,
                    });

            // Note: This could actually be shared across pipelines that have the same bind group layout (better performance).
            let pipeline_layout =
                d.device
                    .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: None,
                        bind_group_layouts: &[Some(&bind_group_layout)],
                        immediate_size: 0,
                    });

            (Some(bind_group_layout), Some(pipeline_layout))
        } else {
            (None, None)
        };

        let p = d
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: pipeline_layout.as_ref(),
                vertex: self
                    .vertex
                    .create_vertex_state(d, &vertex_constants, &vertex_buffers)?,
                primitive: self.primitive,
                depth_stencil: self.depth_stencil,
                multisample: self.multisample,
                fragment: self
                    .fragment
                    .create_fragment_state(d, &fragment_constants)?,
                multiview_mask: self.multiview_mask,
                cache: None,
            });
        Ok((
            p,
            bind_group_layout,
            self.bind_group_parameters,
            self.range_parameter,
            self.index_buffer,
            self.vertex_buffers,
        ))
    }
}

#[derive(Debug)]
pub struct VertexState {
    pub shader_module: Option<Stored<Wgpu, Program>>,
    //pub entry_point: Option<String>, - not required, part of the shader module stored value
    pub compilation_options: PipelineCompilationOptions,
    pub buffers: Vec<VertexBufferLayout>,
}
impl VertexState {
    pub(crate) fn create_buffer_layouts<'a>(&'a self) -> Vec<wgpu::VertexBufferLayout<'a>> {
        self.buffers
            .iter()
            .map(|b| wgpu::VertexBufferLayout {
                array_stride: b.array_stride,
                step_mode: b.step_mode,
                attributes: &b.attributes,
            })
            .collect()
    }

    pub(crate) fn create_vertex_state<'a>(
        &'a self,
        d: &'a WgpuDeviceInstance,
        constants: &'a [(&'a str, f64)],
        buffers: &'a [wgpu::VertexBufferLayout<'a>],
    ) -> Result<wgpu::VertexState<'a>, WgpuError> {
        match &self.shader_module {
            Some(m) => match d.storage.get(m.stored_data()) {
                crate::data::WgpuStoredValue::Program(_, m, entry) => Ok(wgpu::VertexState {
                    module: m,
                    entry_point: entry.as_ref().map(|s| s.as_str()),
                    compilation_options: self
                        .compilation_options
                        .create_pipeline_compilation_options(constants),
                    buffers,
                }),
                _ => Err(WgpuError::GeneralError(
                    "Invalid shader module reference".to_string(),
                )),
            },
            None => Err(WgpuError::GeneralError(
                "Vertex shader module is required".to_string(),
            )),
        }
    }
}

#[derive(Debug)]
pub struct VertexBufferLayout {
    pub array_stride: wgpu::BufferAddress,
    pub step_mode: wgpu::VertexStepMode,
    pub attributes: Vec<wgpu::VertexAttribute>,
}

#[derive(Debug)]
pub struct FragmentState {
    pub shader_module: Option<Stored<Wgpu, Program>>,
    //pub entry_point: Option<String>, - not required, part of the shader module stored value
    pub compilation_options: PipelineCompilationOptions,
    pub targets: Vec<Option<wgpu::ColorTargetState>>,
}
impl FragmentState {
    pub(crate) fn create_fragment_state<'a>(
        &'a self,
        d: &'a WgpuDeviceInstance,
        constants: &'a [(&'a str, f64)],
    ) -> Result<Option<wgpu::FragmentState<'a>>, WgpuError> {
        match &self.shader_module {
            Some(m) => match d.storage.get(m.stored_data()) {
                crate::data::WgpuStoredValue::Program(_, m, entry) => {
                    let module = m;
                    let entry_point = entry.as_ref().map(|s| s.as_str());
                    Ok(Some(wgpu::FragmentState {
                        module,
                        entry_point,
                        compilation_options: self
                            .compilation_options
                            .create_pipeline_compilation_options(constants),
                        targets: &self.targets,
                    }))
                }
                _ => Err(WgpuError::GeneralError(
                    "Invalid shader module reference".to_string(),
                )),
            },
            None => Ok(None),
        }
    }
}

#[derive(Debug)]
pub struct PipelineCompilationOptions {
    pub constants: Vec<(String, f64)>,
    pub zero_initialize_workgroup_memory: bool,
}
impl PipelineCompilationOptions {
    pub(crate) fn create_constants_slice<'a>(&'a self) -> Vec<(&'a str, f64)> {
        self.constants
            .iter()
            .map(|(name, value)| (name.as_str(), *value))
            .collect()
    }

    pub(crate) fn create_pipeline_compilation_options<'a>(
        &'a self,
        constants: &'a [(&'a str, f64)],
    ) -> wgpu::PipelineCompilationOptions<'a> {
        wgpu::PipelineCompilationOptions {
            constants,
            zero_initialize_workgroup_memory: self.zero_initialize_workgroup_memory,
        }
    }
}

pub struct ComputePipelineData {
    pub shader_module: Option<Stored<Wgpu, Program>>,
    pub compilation_options: PipelineCompilationOptions,
    pub bind_group_layouts: Vec<wgpu::BindGroupLayoutEntry>,

    // Parameter data
    pub workgroup: Option<ParameterSource>,
    pub bind_group_parameters: Vec<BindGroupParameter>,
    //
    /*
    pub struct ComputePipelineDescriptor<'a> {
        pub label: Label<'a>,
        pub layout: Option<&'a PipelineLayout>,
        pub module: &'a ShaderModule,
        pub entry_point: Option<&'a str>,
        pub compilation_options: PipelineCompilationOptions<'a>,
    }
         */
}
impl ComputePipelineData {
    pub(crate) fn new(
        d: &WgpuDeviceInstance,
        _compute_pipeline: &WgpuComputePassInstance,
        dyn_params: &[(StoredData<Wgpu>, ParameterAccessMode)],
        static_params: &[(StoredData<Wgpu>, ParameterAccessMode)],
    ) -> Self {
        let mut data = Self {
            shader_module: None,
            compilation_options: PipelineCompilationOptions {
                constants: Vec::new(),
                zero_initialize_workgroup_memory: true,
            },
            bind_group_layouts: Vec::new(),
            bind_group_parameters: Vec::new(),
            workgroup: None,
        };

        let dyn_iter = dyn_params
            .iter()
            .enumerate()
            .map(|(idx, (p, access_mode))| {
                (p, access_mode, ParameterSource::DynamicParameter(idx))
            });
        let static_iter = static_params
            .iter()
            .map(|(p, access_mode)| (p, access_mode, ParameterSource::StoredValue(p.clone())));

        for (p, access_mode, source) in dyn_iter.chain(static_iter) {
            let mut v = d.storage.get(p);

            match v {
                crate::data::WgpuStoredValue::BufferOffset(src, ..) => {
                    // Buffer offsets don't change the underlying definition, return the source buffer for parameter processing
                    // to avoid duplicating work.
                    v = d.storage.get(src);
                }
                _ => {}
            }

            match v {
                crate::data::WgpuStoredValue::SurfaceTexture => {
                    // Surface textures can't be used as shader parameters, ignore (will be handled by validation process)
                }
                crate::data::WgpuStoredValue::Texture(t) => {
                    // Textures are handled in the bind group parameters
                    let binding = data.bind_group_layouts.len() as u32;
                    data.bind_group_layouts.push(wgpu::BindGroupLayoutEntry {
                        binding,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: t.view_dim,
                            multisampled: false,
                        },
                        count: None,
                    });
                    data.bind_group_parameters
                        .push(BindGroupParameter { binding, source });
                }
                crate::data::WgpuStoredValue::TextureOffset(o) => {
                    // Textures are handled in the bind group parameters
                    let binding = data.bind_group_layouts.len() as u32;
                    data.bind_group_layouts.push(wgpu::BindGroupLayoutEntry {
                        binding,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: o.view_dim,
                            multisampled: false,
                        },
                        count: None,
                    });
                    data.bind_group_parameters
                        .push(BindGroupParameter { binding, source });
                }
                crate::data::WgpuStoredValue::Sampler(_s, t) => {
                    // Samplers are handled in the bind group parameters
                    let binding = data.bind_group_layouts.len() as u32;
                    data.bind_group_layouts.push(wgpu::BindGroupLayoutEntry {
                        binding,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Sampler(*t),
                        count: None,
                    });
                    data.bind_group_parameters
                        .push(BindGroupParameter { binding, source });
                }
                crate::data::WgpuStoredValue::Program(t, _shader_module, _entry_point) => {
                    let prog = unsafe { p.clone().unchecked_cast() };
                    match t {
                        ProgramType::Compute => {
                            data.shader_module = Some(prog);
                        }
                        _ => {
                            // Vertex and fragment shaders can't be used in compute pipelines, ignore (will be handled by validation process)
                        }
                    }
                }
                crate::data::WgpuStoredValue::RenderRanges(_) => {
                    // Render ranges can't be used in compute pipelines, ignore (will be handled by validation process)
                }
                crate::data::WgpuStoredValue::ComputeWorkgroup(_) => {
                    // Compute workgroups are handled as a parameter source for the compute pipeline itself, so we don't add them to the bind groups
                    data.workgroup = Some(source);
                }
                crate::data::WgpuStoredValue::Buffer(b) => {
                    match b.buffer_type {
                        crate::data::WgpuBufferType::VertexBuffer
                        | crate::data::WgpuBufferType::InstanceBuffer => {
                            let struct_layout = match b.struct_layout {
                                Some(layout) => layout,
                                None => continue, // If we don't have a struct layout, we can't configure the buffer, so skip it (will be handled by validation process)
                            };

                            // Vertex and instance buffers go into the bind groups (as storage buffers)
                            let binding = data.bind_group_layouts.len() as u32;
                            data.bind_group_layouts.push(wgpu::BindGroupLayoutEntry {
                                binding,
                                visibility: wgpu::ShaderStages::COMPUTE,
                                ty: wgpu::BindingType::Buffer {
                                    ty: wgpu::BufferBindingType::Storage {
                                        read_only: access_mode.is_read(),
                                    },
                                    has_dynamic_offset: false,
                                    min_binding_size: wgpu::BufferSize::new(
                                        (struct_layout.size as u64) * (b.len as u64),
                                    ),
                                },
                                count: None,
                            });
                            data.bind_group_parameters
                                .push(BindGroupParameter { binding, source });
                        }
                        crate::data::WgpuBufferType::IndexBufferU16
                        | crate::data::WgpuBufferType::IndexBufferU32 => {
                            // Index buffers can't be used in compute pipelines, ignore (will be handled by validation process)
                        }
                        crate::data::WgpuBufferType::UniformBuffer => {
                            let struct_layout = match b.struct_layout {
                                Some(layout) => layout,
                                None => continue, // If we don't have a struct layout, we can't configure the uniform buffer, so skip it (will be handled by validation process)
                            };

                            // Uniform buffers go into the bind groups
                            let binding = data.bind_group_layouts.len() as u32;
                            data.bind_group_layouts.push(wgpu::BindGroupLayoutEntry {
                                binding,
                                visibility: wgpu::ShaderStages::COMPUTE,
                                ty: wgpu::BindingType::Buffer {
                                    ty: wgpu::BufferBindingType::Uniform,
                                    has_dynamic_offset: false,
                                    min_binding_size: wgpu::BufferSize::new(
                                        struct_layout.size as u64,
                                    ),
                                },
                                count: None,
                            });
                            data.bind_group_parameters
                                .push(BindGroupParameter { binding, source });
                        }
                        crate::data::WgpuBufferType::StorageBuffer => {
                            let struct_layout = match b.struct_layout {
                                Some(layout) => layout,
                                None => continue, // If we don't have a struct layout, we can't configure the storage buffer, so skip it (will be handled by validation process)
                            };

                            // Storage buffers go into the bind groups
                            let binding = data.bind_group_layouts.len() as u32;
                            data.bind_group_layouts.push(wgpu::BindGroupLayoutEntry {
                                binding,
                                visibility: wgpu::ShaderStages::COMPUTE,
                                ty: wgpu::BindingType::Buffer {
                                    ty: wgpu::BufferBindingType::Storage {
                                        read_only: access_mode.is_read(),
                                    },
                                    has_dynamic_offset: false,
                                    min_binding_size: wgpu::BufferSize::new(
                                        (struct_layout.size as u64) * (b.len as u64),
                                    ),
                                },
                                count: None,
                            });
                            data.bind_group_parameters
                                .push(BindGroupParameter { binding, source });
                        }
                    }
                }
                crate::data::WgpuStoredValue::BufferOffset(..) => {
                    // This will have been already resolved to the underlying buffer (see the beginning of the loop)
                    unreachable!();
                }
            }
        }

        data
    }

    pub(crate) fn create_pipeline(
        self,
        d: &WgpuDeviceInstance,
    ) -> Result<
        (
            wgpu::ComputePipeline,
            Option<BindGroupLayout>,
            Vec<BindGroupParameter>,
            ParameterSource,
        ),
        WgpuError,
    > {
        let (program, entry) = match self.shader_module {
            Some(m) => match d.storage.get(m.stored_data()) {
                crate::data::WgpuStoredValue::Program(ProgramType::Compute, m, entry) => {
                    (m, entry.as_ref().map(|s| s.as_str()))
                }
                _ => {
                    return Err(WgpuError::GeneralError(
                        "Invalid shader module reference".to_string(),
                    ));
                }
            },
            None => {
                return Err(WgpuError::GeneralError(
                    "Compute shader module is required".to_string(),
                ));
            }
        };
        let workgroup = match self.workgroup {
            Some(w) => w,
            None => {
                return Err(WgpuError::GeneralError(
                    "Compute pipeline requires a compute workgroup parameter.".into(),
                ));
            }
        };

        let (bind_group_layout, pipeline_layout) = if !self.bind_group_layouts.is_empty() {
            let bind_group_layout =
                d.device
                    .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                        label: None,
                        entries: &self.bind_group_layouts,
                    });

            // Note: This could actually be shared across pipelines that have the same bind group layout (better performance).
            let pipeline_layout =
                d.device
                    .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: None,
                        bind_group_layouts: &[Some(&bind_group_layout)],
                        immediate_size: 0,
                    });

            (Some(bind_group_layout), Some(pipeline_layout))
        } else {
            (None, None)
        };

        let constants = self.compilation_options.create_constants_slice();
        let opts = self
            .compilation_options
            .create_pipeline_compilation_options(&constants);

        let compiled = d
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: None,
                layout: pipeline_layout.as_ref(),
                module: program,
                entry_point: entry,
                compilation_options: opts,
                cache: None,
            });

        Ok((
            compiled,
            bind_group_layout,
            self.bind_group_parameters,
            workgroup,
        ))
    }
}
