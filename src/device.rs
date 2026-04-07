use std::mem::MaybeUninit;

use crate::{
    Wgpu, WgpuError, WgpuInit,
    data::{
        Offset, StoredTexture, StoredTextureOffset, TextureTargetType, WgpuBufferType,
        WgpuStoredValue,
    },
    surface::WgpuSurfaceInstance,
};
use pgfx::*;
use wgpu::util::DeviceExt;

pub struct WgpuDeviceInstance {
    pub(crate) instance: wgpu::Instance,
    pub(crate) adapter: wgpu::Adapter,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) storage: MemoryStorage<Wgpu>,
}
impl WgpuDeviceInstance {
    pub(crate) fn new_with_surface(
        mut init: WgpuInit,
        storage: MemoryStorage<Wgpu>,
    ) -> Result<(Self, WgpuSurfaceInstance), WgpuError> {
        // For all targets other than WASM, the adapter can be initialized without async.
        #[cfg(not(target_arch = "wasm32"))]
        {
            if init.preconfigured_adapter.is_none() {
                // If the adapter hasn't already been initialized by the user, do it now.
                pollster::block_on(init.init_adapter())?;
            }
        }

        let cfg = init
            .preconfigured_adapter
            .take()
            .expect("Adapter must be initialized in async context. Call WgpuInit::init_adapter() before creating the device.");

        let device_data = Self {
            instance: cfg.instance,
            adapter: cfg.adapter,
            device: cfg.device,
            queue: cfg.queue,
            storage,
        };

        let mut surface_data = WgpuSurfaceInstance::new(
            &cfg.window,
            cfg.unchecked_surface,
            init.srgb_swapchain,
            init.present_mode,
        );
        surface_data.configure_surface(&device_data);

        Ok((device_data, surface_data))
    }

    fn create_texture_data<P: PixelType<Wgpu>>(
        &self,
        data: TextureData<'_, P>,
        options: <Wgpu as Backend>::LoadOptions,
    ) -> Result<WgpuStoredValue, <Wgpu as Backend>::Error> {
        let texture_usages = options.as_texture_usages_for(&data)?;

        let pixel_layout = P::device_pixel_layout()?;

        let (texture_dim, texture_view_dim, extent, is_alloc) = match &data {
            TextureData::AllocTexture1d(dim) => (
                wgpu::TextureDimension::D1,
                wgpu::TextureViewDimension::D1,
                wgpu::Extent3d {
                    width: dim[0],
                    height: 1,
                    depth_or_array_layers: 1,
                },
                true,
            ),
            TextureData::Texture1d(t) => (
                wgpu::TextureDimension::D1,
                wgpu::TextureViewDimension::D1,
                wgpu::Extent3d {
                    width: t.dim()[0],
                    height: 1,
                    depth_or_array_layers: 1,
                },
                false,
            ),
            TextureData::AllocTexture1dArray(..) => {
                return Err(WgpuError::UnsupportedFeature(
                    "1D texture arrays are not supported".into(),
                ));
            }
            TextureData::Texture1dArray(..) => {
                return Err(WgpuError::UnsupportedFeature(
                    "1D texture arrays are not supported".into(),
                ));
            }
            TextureData::AllocTexture2d(dim) => (
                wgpu::TextureDimension::D2,
                wgpu::TextureViewDimension::D2,
                wgpu::Extent3d {
                    width: dim[0],
                    height: dim[1],
                    depth_or_array_layers: 1,
                },
                true,
            ),
            TextureData::Texture2d(t) => (
                wgpu::TextureDimension::D2,
                wgpu::TextureViewDimension::D2,
                wgpu::Extent3d {
                    width: t.dim()[0],
                    height: t.dim()[1],
                    depth_or_array_layers: 1,
                },
                false,
            ),
            TextureData::AllocTexture2dArray(dim, len) => (
                wgpu::TextureDimension::D2,
                wgpu::TextureViewDimension::D2Array,
                wgpu::Extent3d {
                    width: dim[0],
                    height: dim[1],
                    depth_or_array_layers: *len as u32,
                },
                true,
            ),
            TextureData::Texture2dArray(t) => (
                wgpu::TextureDimension::D2,
                wgpu::TextureViewDimension::D2Array,
                wgpu::Extent3d {
                    width: t.dim()[0],
                    height: t.dim()[1],
                    depth_or_array_layers: t.len() as u32,
                },
                false,
            ),
            TextureData::AllocTexture3d(dim) => (
                wgpu::TextureDimension::D3,
                wgpu::TextureViewDimension::D3,
                wgpu::Extent3d {
                    width: dim[0],
                    height: dim[1],
                    depth_or_array_layers: dim[2],
                },
                true,
            ),
            TextureData::Texture3d(t) => (
                wgpu::TextureDimension::D3,
                wgpu::TextureViewDimension::D3,
                wgpu::Extent3d {
                    width: t.dim()[0],
                    height: t.dim()[1],
                    depth_or_array_layers: t.dim()[2],
                },
                false,
            ),
            TextureData::AllocTextureCube(dim) => (
                wgpu::TextureDimension::D2,
                wgpu::TextureViewDimension::Cube,
                wgpu::Extent3d {
                    width: dim[0],
                    height: dim[1],
                    depth_or_array_layers: 6,
                },
                true,
            ),
            TextureData::TextureCube(t) => (
                wgpu::TextureDimension::D2,
                wgpu::TextureViewDimension::Cube,
                wgpu::Extent3d {
                    width: t.face_dim()[0],
                    height: t.face_dim()[1],
                    depth_or_array_layers: 6,
                },
                false,
            ),
        };

        let target_type = if is_alloc {
            if pixel_layout.is_depth {
                if pixel_layout.is_stencil {
                    TextureTargetType::DepthStencil
                } else {
                    TextureTargetType::Depth
                }
            } else if pixel_layout.is_stencil {
                TextureTargetType::Stencil
            } else {
                TextureTargetType::Color
            }
        } else {
            TextureTargetType::None
        };

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: texture_dim,
            format: pixel_layout.format,
            usage: texture_usages,
            view_formats: &[],
        });

        match &data {
            TextureData::Texture1d(t) => {
                let dim = t.dim();
                let bytes = unsafe {
                    let v = t.data();
                    std::slice::from_raw_parts(
                        v.as_ptr() as *const u8,
                        v.len() * std::mem::size_of::<P>(),
                    )
                };
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        aspect: wgpu::TextureAspect::All,
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                    },
                    bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: pixel_layout
                            .format
                            .block_copy_size(None)
                            .map(|n| n * dim[0]),
                        rows_per_image: None,
                    },
                    extent,
                );
            }
            TextureData::Texture2d(t) => {
                let dim = t.dim();
                let bytes = unsafe {
                    let v = t.data();
                    std::slice::from_raw_parts(
                        v.as_ptr() as *const u8,
                        v.len() * std::mem::size_of::<P>(),
                    )
                };
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        aspect: wgpu::TextureAspect::All,
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                    },
                    bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: pixel_layout
                            .format
                            .block_copy_size(None)
                            .map(|n| n * dim[0]),
                        rows_per_image: Some(dim[1]),
                    },
                    extent,
                );
            }
            TextureData::Texture2dArray(_t) => {
                return Err(WgpuError::UnsupportedFeature("Not yet supported"));
            }
            TextureData::Texture3d(t) => {
                let dim = t.dim();
                let bytes = unsafe {
                    let v = t.data();
                    std::slice::from_raw_parts(
                        v.as_ptr() as *const u8,
                        v.len() * std::mem::size_of::<P>(),
                    )
                };
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        aspect: wgpu::TextureAspect::All,
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                    },
                    bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: pixel_layout
                            .format
                            .block_copy_size(None)
                            .map(|n| n * dim[0]),
                        rows_per_image: Some(dim[1]),
                    },
                    extent,
                );
            }
            TextureData::TextureCube(_t) => {
                return Err(WgpuError::UnsupportedFeature("Not yet supported"));
            }

            TextureData::Texture1dArray(_) => unreachable!(),

            TextureData::AllocTexture1d(_)
            | TextureData::AllocTexture1dArray(_, _)
            | TextureData::AllocTexture2d(_)
            | TextureData::AllocTexture2dArray(_, _)
            | TextureData::AllocTexture3d(_)
            | TextureData::AllocTextureCube(_) => {
                // GPU-allocated, no need to upload data from the CPU
            }
        }

        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(texture_view_dim),
            ..Default::default()
        });

        Ok(WgpuStoredValue::Texture(StoredTexture {
            texture,
            view,
            view_dim: texture_view_dim,
            options,
            target_type,
            image_dim: [extent.width, extent.height],
            array_layers: extent.depth_or_array_layers,
        }))
    }

    fn buffer_with_padding<'a>(
        &self,
        src: &'a BufferData<'_>,
        temporary: &'a mut Vec<u8>,
    ) -> (&'a [u8], usize) {
        match src {
            BufferData::UniformBuffer {
                data,
                struct_layout,
                orig_len,
            } => {
                let uniform_alignment = {
                    let alignment = self.device.limits().min_uniform_buffer_offset_alignment
                        as wgpu::BufferAddress;
                    wgpu::util::align_to(struct_layout.size as _, alignment) as usize
                };

                let total_size = uniform_alignment * *orig_len;
                if data.len() == total_size {
                    // Data is already correctly padded, can be uploaded directly without copying
                    return (data, uniform_alignment);
                }
                *temporary = Vec::with_capacity(total_size);
                for i in 0..*orig_len {
                    let start = i * struct_layout.size;
                    let end = start + struct_layout.size;
                    temporary.extend_from_slice(&data[start..end]);
                    temporary
                        .extend(std::iter::repeat(0).take(uniform_alignment - struct_layout.size));
                }
                (temporary.as_slice(), uniform_alignment)
            }
            _ => {
                let struct_size = match src {
                    BufferData::IndexBufferU16 { .. } => std::mem::size_of::<u16>(),
                    BufferData::IndexBufferU32 { .. } => std::mem::size_of::<u32>(),
                    BufferData::VertexBuffer { struct_layout, .. } => struct_layout.size,
                    BufferData::InstanceBuffer { struct_layout, .. } => struct_layout.size,
                    BufferData::UniformBuffer { struct_layout, .. } => struct_layout.size,
                    BufferData::StorageBuffer { struct_layout, .. } => struct_layout.size,
                };
                // No strict alignment requirement, return as-is
                (src.as_bytes(), struct_size)
            }
        }
    }
}
impl BackendDeviceInstance<Wgpu> for WgpuDeviceInstance {
    fn load_buffer_data(
        &mut self,
        data: BufferData<'_>,
        options: <Wgpu as Backend>::LoadOptions,
    ) -> Result<StoredData<Wgpu>, <Wgpu as Backend>::Error> {
        let usages = options.as_buffer_usages_for(&data)?;

        let t = match data {
            BufferData::VertexBuffer { .. } => WgpuBufferType::VertexBuffer,
            BufferData::InstanceBuffer { .. } => WgpuBufferType::InstanceBuffer,
            BufferData::IndexBufferU16 { .. } => WgpuBufferType::IndexBufferU16,
            BufferData::IndexBufferU32 { .. } => WgpuBufferType::IndexBufferU32,
            BufferData::UniformBuffer { .. } => WgpuBufferType::UniformBuffer,
            BufferData::StorageBuffer { .. } => WgpuBufferType::StorageBuffer,
        };

        let (struct_layout, len) = match data {
            BufferData::IndexBufferU16 { data } => (None, data.len()),
            BufferData::IndexBufferU32 { data } => (None, data.len()),
            BufferData::VertexBuffer {
                struct_layout,
                orig_len,
                ..
            } => (Some(struct_layout), orig_len),
            BufferData::InstanceBuffer {
                struct_layout,
                orig_len,
                ..
            } => (Some(struct_layout), orig_len),
            BufferData::UniformBuffer {
                struct_layout,
                orig_len,
                ..
            } => (Some(struct_layout), orig_len),
            BufferData::StorageBuffer {
                struct_layout,
                orig_len,
                ..
            } => (Some(struct_layout), orig_len),
        };

        let mut temporary = Vec::new();
        let (contents, aligned_size) = self.buffer_with_padding(&data, &mut temporary);

        let buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents,
                usage: usages.clone(),
            });

        let b = crate::data::StoredBuffer {
            buffer: buf,
            buffer_type: t,
            struct_layout,
            len,
            usages,
            aligned_size,
        };

        let v = self.storage.store(WgpuStoredValue::Buffer(b));
        Ok(v)
    }

    fn reload_buffer_data(
        &mut self,
        data: BufferData<'_>,
        dest: &StoredData<Wgpu>,
    ) -> Result<(), <Wgpu as Backend>::Error> {
        let mut temporary = Vec::new();
        let (contents, _aligned_size) = self.buffer_with_padding(&data, &mut temporary);

        match self.storage.get_mut(dest) {
            WgpuStoredValue::Buffer(b) => {
                let new_buf = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: None,
                        contents,
                        usage: b.usages.clone(),
                    });
                b.buffer = new_buf;
                b.len = data.orig_len();
                Ok(())
            }
            _ => Err(WgpuError::GeneralError(
                "Attempted to write buffer data to a non-buffer stored value.".to_string(),
            )
            .into()),
        }
    }

    fn load_texture_data<P: PixelType<Wgpu>>(
        &mut self,
        data: TextureData<'_, P>,
        options: <Wgpu as Backend>::LoadOptions,
    ) -> Result<StoredData<Wgpu>, <Wgpu as Backend>::Error> {
        let v = self.create_texture_data(data, options)?;
        Ok(self.storage.store(v))
    }

    fn reload_texture_data<P: PixelType<Wgpu>>(
        &mut self,
        data: TextureData<'_, P>,
        dest: &StoredData<Wgpu>,
    ) -> Result<(), <Wgpu as Backend>::Error> {
        let options = match self.storage.get(dest) {
            WgpuStoredValue::Texture(t) => t.options.clone(),
            _ => {
                return Err(WgpuError::GeneralError(
                    "Attempted to write texture data to a non-texture stored value.".to_string(),
                )
                .into());
            }
        };
        let v = self.create_texture_data(data, options)?;
        *self.storage.get_mut(dest) = v;
        Ok(())
    }

    fn load_sampler(
        &mut self,
        sampler: Sampler,
        _options: <Wgpu as Backend>::LoadOptions,
    ) -> Result<StoredData<Wgpu>, <Wgpu as Backend>::Error> {
        let mag_filter = match sampler.magnify_type() {
            SamplerType::Nearest => wgpu::FilterMode::Nearest,
            SamplerType::Linear => wgpu::FilterMode::Linear,
            _ => {
                return Err(WgpuError::UnsupportedFeature(
                    "Unsupported magnification filter type.",
                ));
            }
        };
        let min_filter = match sampler.minify_type() {
            SamplerType::Nearest => wgpu::FilterMode::Nearest,
            SamplerType::Linear => wgpu::FilterMode::Linear,
            _ => {
                return Err(WgpuError::UnsupportedFeature(
                    "Unsupported minification filter type.",
                ));
            }
        };
        let address_mode = match sampler.repeat() {
            SamplerRepeat::Clamp => wgpu::AddressMode::ClampToEdge,
            SamplerRepeat::Repeat => wgpu::AddressMode::Repeat,
            SamplerRepeat::Mirror => wgpu::AddressMode::MirrorRepeat,
            _ => {
                return Err(WgpuError::UnsupportedFeature("Unsupported address mode."));
            }
        };
        let s = self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: None,
            address_mode_u: address_mode,
            address_mode_v: address_mode,
            address_mode_w: address_mode,
            mag_filter,
            min_filter,
            ..Default::default()
        });
        let v = self.storage.store(WgpuStoredValue::Sampler(
            s,
            wgpu::SamplerBindingType::Filtering,
        ));
        Ok(v)
    }

    fn reload_sampler(
        &mut self,
        _sampler: Sampler,
        _dest: &StoredData<Wgpu>,
    ) -> Result<(), <Wgpu as Backend>::Error> {
        Err(WgpuError::UnsupportedFeature(
            "Create new sampler instead of reloading existing one.",
        ))
    }

    fn load_program(
        &mut self,
        program: &ProgramRef,
        _options: <Wgpu as Backend>::LoadOptions,
    ) -> Result<StoredData<Wgpu>, <Wgpu as Backend>::Error> {
        let shader_module = match &program.source {
            ProgramCodeRef::Text(src) => {
                self.device
                    .create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: program.name,
                        source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(src)),
                    })
            }
            ProgramCodeRef::Compiled(_bytes) => {
                /*
                self.device
                    .create_shader_module_passthrough(wgpu::ShaderModuleDescriptorPassthrough {
                        label: program.name,
                        source: wgpu::ShaderSource::SpirV(std::borrow::Cow::Borrowed(bytes)),
                    })
                */
                return Err(WgpuError::UnsupportedFeature(
                    "Loading precompiled shader modules is not yet implemented",
                ));
            }
        };
        let entry_point = program.entry_point.map(|v| v.to_owned());

        let v = self.storage.store(WgpuStoredValue::Program(
            program.program_type,
            shader_module,
            entry_point,
        ));
        Ok(v)
    }

    fn reload_program(
        &mut self,
        _program: &ProgramRef,
        _dest: &StoredData<Wgpu>,
    ) -> Result<(), <Wgpu as Backend>::Error> {
        Err(WgpuError::UnsupportedFeature(
            "Reloading programs is not supported",
        ))
    }

    fn load_render_ranges(
        &mut self,
        ranges: RenderRanges,
        _options: <Wgpu as Backend>::LoadOptions,
    ) -> Result<StoredData<Wgpu>, <Wgpu as Backend>::Error> {
        let v = self.storage.store(WgpuStoredValue::RenderRanges(ranges));
        Ok(v)
    }

    fn reload_render_ranges(
        &mut self,
        ranges: RenderRanges,
        dest: &StoredData<Wgpu>,
    ) -> Result<(), <Wgpu as Backend>::Error> {
        *self.storage.get_mut(dest) = WgpuStoredValue::RenderRanges(ranges);
        Ok(())
    }

    fn load_compute_workgroup(
        &mut self,
        workgroup: ComputeWorkgroup,
        _options: <Wgpu as Backend>::LoadOptions,
    ) -> Result<StoredData<Wgpu>, <Wgpu as Backend>::Error> {
        let v = self
            .storage
            .store(WgpuStoredValue::ComputeWorkgroup(workgroup));
        Ok(v)
    }

    fn reload_compute_workgroup(
        &mut self,
        workgroup: ComputeWorkgroup,
        dest: &StoredData<Wgpu>,
    ) -> Result<(), <Wgpu as Backend>::Error> {
        *self.storage.get_mut(dest) = WgpuStoredValue::ComputeWorkgroup(workgroup);
        Ok(())
    }

    fn flush_deletes(&mut self) -> Result<(), <Wgpu as Backend>::Error> {
        self.storage.flush_deletes();
        Ok(())
    }

    fn debug_value<'a>(&'a mut self, value: &StoredData<Wgpu>) -> &'a dyn std::fmt::Debug {
        self.storage.get(value)
    }

    fn background_to_foreground(
        &mut self,
        _value: <Wgpu as Backend>::SendStoredValue,
    ) -> Result<StoredData<Wgpu>, <Wgpu as Backend>::Error> {
        Err(WgpuError::UnsupportedFeature(
            "Background devices are not yet supported",
        ))
    }

    fn foreground_to_background(
        &mut self,
        _value: StoredData<Wgpu>,
    ) -> Result<StoredSendData<Wgpu>, <Wgpu as Backend>::Error> {
        Err(WgpuError::UnsupportedFeature(
            "Background devices are not yet supported",
        ))
    }

    fn try_index(
        &mut self,
        v: &StoredData<Wgpu>,
        index: usize,
    ) -> Result<StoredData<Wgpu>, <Wgpu as Backend>::Error> {
        match self.storage.get(v) {
            WgpuStoredValue::Texture(t) => match t.view_dim {
                wgpu::TextureViewDimension::D2Array => {
                    if index >= t.array_layers as usize {
                        return Err(WgpuError::IndexOutOfBounds(index));
                    }

                    let view = t.texture.create_view(&wgpu::TextureViewDescriptor {
                        label: None,
                        format: None,
                        dimension: Some(wgpu::TextureViewDimension::D2),
                        usage: None,
                        aspect: wgpu::TextureAspect::All,
                        base_mip_level: 0,
                        mip_level_count: None,
                        base_array_layer: index as u32,
                        array_layer_count: Some(1),
                    });

                    let offset = Offset::single(index);

                    let result =
                        self.storage
                            .store(WgpuStoredValue::TextureOffset(StoredTextureOffset {
                                src: v.clone(),
                                offset,
                                view,
                                view_dim: wgpu::TextureViewDimension::D2,
                            }));
                    Ok(result)
                }
                wgpu::TextureViewDimension::CubeArray => {
                    // This could be implemented
                    Err(WgpuError::UnsupportedFeature(
                        "Indexing not yet supported for cube map arrays",
                    ))
                }

                wgpu::TextureViewDimension::D1
                | wgpu::TextureViewDimension::D2
                | wgpu::TextureViewDimension::Cube
                | wgpu::TextureViewDimension::D3 => Err(WgpuError::UnsupportedFeature(
                    "Indexing not supported for this type",
                )),
            },
            WgpuStoredValue::TextureOffset(o) => {
                // Compute the new offset, then hand it back to try_index to do the actual work.
                let src = o.src.clone();
                let new_offset = o.offset.single_at(index)?;
                self.try_index(&src, new_offset.get_start())
            }
            WgpuStoredValue::Buffer(b) => {
                // Bounds check
                if index >= b.len {
                    return Err(WgpuError::IndexOutOfBounds(index));
                }

                let offset = Offset::single(index);
                let result = self
                    .storage
                    .store(WgpuStoredValue::BufferOffset(v.clone(), offset));
                Ok(result)
            }
            WgpuStoredValue::BufferOffset(src, offset) => {
                // Compute the new offset, then hand it back to try_index to do the actual work.
                let src = src.clone();
                let new_offset = offset.single_at(index)?;
                self.try_index(&src, new_offset.get_start())
            }

            WgpuStoredValue::SurfaceTexture
            | WgpuStoredValue::Sampler(..)
            | WgpuStoredValue::Program(..)
            | WgpuStoredValue::RenderRanges(..)
            | WgpuStoredValue::ComputeWorkgroup(..) => Err(WgpuError::UnsupportedFeature(
                "Indexing not supported for this type",
            )),
        }
    }

    fn try_slice<Bounds: std::ops::RangeBounds<usize>>(
        &mut self,
        v: &StoredData<Wgpu>,
        range: Bounds,
    ) -> Result<StoredData<Wgpu>, <Wgpu as Backend>::Error> {
        let _ = (v, range);
        Err(WgpuError::UnsupportedFeature(
            "Slicing is not yet supported",
        ))
    }

    fn len(&mut self, v: &StoredData<Wgpu>) -> usize {
        match self.storage.get(v) {
            WgpuStoredValue::SurfaceTexture
            | WgpuStoredValue::Sampler(..)
            | WgpuStoredValue::Program(..)
            | WgpuStoredValue::RenderRanges(..)
            | WgpuStoredValue::ComputeWorkgroup(..) => 1,
            WgpuStoredValue::Texture(t) => t.array_layers as usize,
            WgpuStoredValue::TextureOffset(o) => o.offset.len(),
            WgpuStoredValue::Buffer(b) => b.len,
            WgpuStoredValue::BufferOffset(_, offset) => offset.len(),
        }
    }

    unsafe fn download_buffer<V>(
        &mut self,
        data: &StoredData<Wgpu>,
    ) -> Result<Vec<V>, <Wgpu as Backend>::Error> {
        match self.storage.get(data) {
            WgpuStoredValue::Buffer(b) => {
                if !b.usages.contains(wgpu::BufferUsages::COPY_SRC) {
                    return Err(WgpuError::UnsupportedFeature(
                        "Downloading buffers requires COPY_SRC usage",
                    )
                    .into());
                }

                let value_byte_len = std::mem::size_of::<V>();
                if value_byte_len == 0 {
                    return Err(WgpuError::UnsupportedFeature(
                        "Downloading zero-sized buffer elements is not supported",
                    )
                    .into());
                }

                let expected_value_byte_len = match b.buffer_type {
                    WgpuBufferType::IndexBufferU16 => std::mem::size_of::<u16>(),
                    WgpuBufferType::IndexBufferU32 => std::mem::size_of::<u32>(),
                    WgpuBufferType::VertexBuffer
                    | WgpuBufferType::InstanceBuffer
                    | WgpuBufferType::UniformBuffer
                    | WgpuBufferType::StorageBuffer => b
                        .struct_layout
                        .map(|layout| layout.size)
                        .unwrap_or(b.aligned_size),
                };

                if value_byte_len != expected_value_byte_len {
                    return Err(WgpuError::GeneralError(format!(
                        "Downloaded buffer element size mismatch: expected {}, got {}",
                        expected_value_byte_len, value_byte_len
                    ))
                    .into());
                }

                let expected_src_len = b.len * b.aligned_size;
                let bytes = crate::download::download_buffer(
                    &self.device,
                    &self.queue,
                    &b.buffer,
                    expected_src_len as wgpu::BufferAddress,
                )?;

                if bytes.len() != expected_src_len {
                    return Err(WgpuError::GeneralError(format!(
                        "Downloaded buffer data length mismatch: expected {}, got {}",
                        expected_src_len,
                        bytes.len()
                    ))
                    .into());
                }

                let mut data: Vec<MaybeUninit<V>> = Vec::with_capacity(b.len);

                for chunk in bytes.chunks(b.aligned_size) {
                    let chunk = &chunk[..value_byte_len];

                    let dest_idx = data.len();
                    data.push(MaybeUninit::uninit());
                    let dest_slice = unsafe {
                        std::slice::from_raw_parts_mut(
                            data.as_mut_ptr().add(dest_idx) as *mut u8,
                            value_byte_len,
                        )
                    };
                    dest_slice.copy_from_slice(chunk);
                }

                if data.len() != b.len {
                    return Err(WgpuError::GeneralError(format!(
                        "Downloaded buffer element count mismatch: expected {}, got {}",
                        b.len,
                        data.len()
                    ))
                    .into());
                }

                let data = unsafe { std::mem::transmute::<Vec<MaybeUninit<V>>, Vec<V>>(data) };
                Ok(data)
            }
            _ => Err(WgpuError::GeneralError(
                "Attempted to download buffer data from a non-buffer stored value.".to_string(),
            )
            .into()),
        }
    }

    unsafe fn download_texture<P: PixelType<Wgpu>, const N: usize>(
        &mut self,
        data: &StoredData<Wgpu>,
    ) -> Result<Texture<P, N>, <Wgpu as Backend>::Error> {
        match self.storage.get(data) {
            WgpuStoredValue::Texture(t) => {
                let (bytes, aligned_bytes_per_row) = crate::download::download_texture(
                    &self.device,
                    &self.queue,
                    &t.texture,
                    t.texture.size(),
                    t.texture.format(),
                )?;

                let [w, h] = t.image_dim;
                let d = if N < 3 { 1 } else { t.array_layers };
                let expected_dest_len = (w * h * d) as usize;
                let row_byte_len = (w as usize) * std::mem::size_of::<P>();

                let mut data: Vec<MaybeUninit<P>> = Vec::with_capacity(expected_dest_len);

                for row in bytes.chunks(aligned_bytes_per_row) {
                    let row = &row[..row_byte_len];

                    let dest_idx = data.len();
                    for _ in 0..w {
                        data.push(MaybeUninit::uninit());
                    }
                    let dest_slice = unsafe {
                        std::slice::from_raw_parts_mut(
                            data.as_mut_ptr().add(dest_idx) as *mut u8,
                            row_byte_len,
                        )
                    };
                    dest_slice.copy_from_slice(row);
                }

                if data.len() != expected_dest_len {
                    return Err(WgpuError::GeneralError(format!(
                        "Downloaded texture data length mismatch: expected {}, got {}",
                        expected_dest_len,
                        data.len()
                    ))
                    .into());
                }

                let mut dim = [0; N];
                if let Some(v) = dim.get_mut(0) {
                    *v = w;
                }
                if let Some(v) = dim.get_mut(1) {
                    *v = h;
                }
                if let Some(v) = dim.get_mut(2) {
                    *v = t.array_layers as u32;
                }
                if N > 3 {
                    return Err(WgpuError::UnsupportedFeature(
                        "Downloading textures with more than 3 dimensions is not supported".into(),
                    )
                    .into());
                }

                let data = unsafe { std::mem::transmute::<Vec<MaybeUninit<P>>, Vec<P>>(data) };
                Ok(Texture::from_parts(dim, data))
            }
            WgpuStoredValue::SurfaceTexture => {
                // Note: This is technically possible, but not implemented
                Err(WgpuError::UnsupportedFeature(
                    "Downloading data from surface textures is not supported",
                )
                .into())
            }
            _ => Err(WgpuError::GeneralError(
                "Attempted to download texture data from a non-texture stored value.".to_string(),
            )
            .into()),
        }
    }

    unsafe fn download_texture_array<P: PixelType<Wgpu>, const N: usize>(
        &mut self,
        data: &StoredData<Wgpu>,
    ) -> Result<TextureArray<P, N>, <Wgpu as Backend>::Error> {
        let _ = data;
        Err(WgpuError::UnsupportedFeature("download_texture_array"))
    }

    unsafe fn download_texture_cube<P: PixelType<Wgpu>>(
        &mut self,
        data: &StoredData<Wgpu>,
    ) -> Result<TextureCube<P>, <Wgpu as Backend>::Error> {
        let _ = data;
        Err(WgpuError::UnsupportedFeature("download_texture_cube"))
    }
}

pub struct WgpuSendDeviceInstance;
impl WgpuSendDeviceInstance {
    pub(crate) fn new(_d: &mut WgpuDeviceInstance) -> Result<Self, WgpuError> {
        Err(WgpuError::UnsupportedFeature(
            "Background devices are not yet supported",
        ))
    }
}
impl BackendSendDeviceInstance<Wgpu> for WgpuSendDeviceInstance {
    fn load_buffer_data(
        &mut self,
        data: BufferData<'_>,
        options: <Wgpu as Backend>::LoadOptions,
    ) -> Result<StoredSendData<Wgpu>, <Wgpu as Backend>::Error> {
        let _ = (data, options);
        Err(WgpuError::UnsupportedFeature(
            "Background devices are not yet supported",
        ))
    }

    fn load_texture_data<P: PixelType<Wgpu>>(
        &mut self,
        data: TextureData<'_, P>,
        options: <Wgpu as Backend>::LoadOptions,
    ) -> Result<StoredSendData<Wgpu>, <Wgpu as Backend>::Error> {
        let _ = (data, options);
        Err(WgpuError::UnsupportedFeature(
            "Background devices are not yet supported",
        ))
    }

    fn load_sampler(
        &mut self,
        sampler: Sampler,
        options: <Wgpu as Backend>::LoadOptions,
    ) -> Result<StoredSendData<Wgpu>, <Wgpu as Backend>::Error> {
        let _ = (sampler, options);
        Err(WgpuError::UnsupportedFeature(
            "Background devices are not yet supported",
        ))
    }

    fn load_program(
        &mut self,
        program: &ProgramRef,
        options: <Wgpu as Backend>::LoadOptions,
    ) -> Result<StoredSendData<Wgpu>, <Wgpu as Backend>::Error> {
        let _ = (program, options);
        Err(WgpuError::UnsupportedFeature(
            "Background devices are not yet supported",
        ))
    }

    fn load_render_ranges(
        &mut self,
        ranges: RenderRanges,
        options: <Wgpu as Backend>::LoadOptions,
    ) -> Result<StoredSendData<Wgpu>, <Wgpu as Backend>::Error> {
        let _ = (ranges, options);
        Err(WgpuError::UnsupportedFeature(
            "Background devices are not yet supported",
        ))
    }

    fn load_compute_workgroup(
        &mut self,
        workgroup: ComputeWorkgroup,
        options: <Wgpu as Backend>::LoadOptions,
    ) -> Result<StoredSendData<Wgpu>, <Wgpu as Backend>::Error> {
        let _ = (workgroup, options);
        Err(WgpuError::UnsupportedFeature(
            "Background devices are not yet supported",
        ))
    }
}
