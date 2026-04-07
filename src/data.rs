use crate::{Wgpu, WgpuError};
use pgfx::*;

#[derive(Clone, Debug, Default)]
pub struct WgpuLoadOptions {
    flags: UsageFlags,
}
impl WgpuLoadOptions {
    pub(crate) fn for_usage(flags: UsageFlags) -> Result<Self, WgpuError> {
        Ok(WgpuLoadOptions { flags })
    }

    pub(crate) fn as_texture_usages_for<V: PixelType<Wgpu>>(
        &self,
        data: &TextureData<V>,
    ) -> Result<wgpu::TextureUsages, WgpuError> {
        let is_alloc = data.is_alloc();

        let mut usages = if is_alloc {
            wgpu::TextureUsages::empty()
        } else {
            wgpu::TextureUsages::COPY_DST
        };

        if self.flags != UsageFlags::NONE {
            let render_read = self.flags.contains_any(UsageFlags::RENDER_READ);
            let render_write = self.flags.contains_any(UsageFlags::RENDER_WRITE);
            let compute_read = self.flags.contains_any(UsageFlags::COMPUTE_READ);
            let compute_write = self.flags.contains_any(UsageFlags::COMPUTE_WRITE);

            if render_read {
                usages |= wgpu::TextureUsages::TEXTURE_BINDING;
            }
            if render_write {
                usages |= wgpu::TextureUsages::RENDER_ATTACHMENT;
            }
            if compute_read || compute_write {
                usages |= wgpu::TextureUsages::STORAGE_BINDING;
            }
        } else {
            // No usage flags were specified, assume the texture will be used for rendering only
            if is_alloc {
                // GPU-allocated textures are typically used as render targets
                usages |= wgpu::TextureUsages::RENDER_ATTACHMENT;
            } else {
                // If it's not allocated, it must be a texture reference, which is typically used for sampling
                usages |= wgpu::TextureUsages::TEXTURE_BINDING;
            }
        }

        if self.flags.contains_any(UsageFlags::COPY_SRC) {
            usages |= wgpu::TextureUsages::COPY_SRC;
        }
        if self.flags.contains_any(UsageFlags::COPY_DST) {
            usages |= wgpu::TextureUsages::COPY_DST;
        }

        Ok(usages)
    }

    pub(crate) fn as_buffer_usages_for(
        &self,
        data: &BufferData<'_>,
    ) -> Result<wgpu::BufferUsages, WgpuError> {
        // Initialize using the default usage based on the buffer type
        // Note: Technically, this is only required for UsageFlags::RENDER_READ
        let mut usages = match data {
            BufferData::VertexBuffer { .. } | BufferData::InstanceBuffer { .. } => {
                wgpu::BufferUsages::VERTEX
            }
            BufferData::IndexBufferU16 { .. } | BufferData::IndexBufferU32 { .. } => {
                wgpu::BufferUsages::INDEX
            }
            BufferData::UniformBuffer { .. } => wgpu::BufferUsages::UNIFORM,
            BufferData::StorageBuffer { .. } => wgpu::BufferUsages::STORAGE,
        };

        // Always need COPY_DST to upload data to the buffer.
        usages |= wgpu::BufferUsages::COPY_DST;

        if self.flags != UsageFlags::NONE {
            // let render_read = self.flags.contains_any(UsageFlags::RENDER_READ);
            // let render_write = self.flags.contains_any(UsageFlags::RENDER_WRITE);
            let compute_read = self.flags.contains_any(UsageFlags::COMPUTE_READ);
            let compute_write = self.flags.contains_any(UsageFlags::COMPUTE_WRITE);

            if compute_read || compute_write {
                usages |= wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::STORAGE;
            }
        } else {
            // No usage flags were specified, assume the buffer will be used for rendering only
        }

        if self.flags.contains_any(UsageFlags::COPY_SRC) {
            usages |= wgpu::BufferUsages::COPY_SRC;
        }
        if self.flags.contains_any(UsageFlags::COPY_DST) {
            usages |= wgpu::BufferUsages::COPY_DST;
        }

        Ok(usages)
    }
}
impl BackendLoadOptions<Wgpu> for WgpuLoadOptions {
    fn create_load_options(
        self,
    ) -> Result<<Wgpu as Backend>::LoadOptions, <Wgpu as Backend>::Error> {
        Ok(self)
    }
}

pub struct WgpuPixelLayout {
    pub format: wgpu::TextureFormat,
    pub is_depth: bool,
    pub is_stencil: bool,
}
impl WgpuPixelLayout {
    pub(crate) fn create_pixel_layout(p: PixelFormat) -> Result<Self, WgpuError> {
        match p {
            PixelFormat::Srgba => Ok(WgpuPixelLayout {
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                is_depth: false,
                is_stencil: false,
            }),
            PixelFormat::Srgb => Err(WgpuError::UnsupportedFeature(
                "Srgb pixel format is not supported by WGPU backend.".into(),
            )),
            PixelFormat::Depth => Ok(WgpuPixelLayout {
                format: wgpu::TextureFormat::Depth32Float,
                is_depth: true,
                is_stencil: false,
            }),
            PixelFormat::DepthStencil => Ok(WgpuPixelLayout {
                format: wgpu::TextureFormat::Depth24PlusStencil8,
                is_depth: true,
                is_stencil: true,
            }),
            PixelFormat::Stencil8 => Ok(WgpuPixelLayout {
                format: wgpu::TextureFormat::Stencil8,
                is_depth: false,
                is_stencil: true,
            }),
            PixelFormat::V1(c) => match c {
                PixelChannel::UNorm8 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::R8Unorm,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::SNorm8 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::R8Snorm,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::UNorm16 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::R16Unorm,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::SNorm16 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::R16Snorm,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::F16 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::R16Float,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::F32 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::R32Float,
                    is_depth: false,
                    is_stencil: false,
                }),
                _ => Err(WgpuError::UnsupportedFeature("Other pixel format")),
            },
            PixelFormat::V2(c) => match c {
                PixelChannel::UNorm8 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::Rg8Unorm,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::SNorm8 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::Rg8Snorm,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::UNorm16 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::Rg16Unorm,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::SNorm16 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::Rg16Snorm,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::F16 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::Rg16Float,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::F32 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::Rg32Float,
                    is_depth: false,
                    is_stencil: false,
                }),
                _ => Err(WgpuError::UnsupportedFeature("Other pixel format")),
            },
            PixelFormat::V3(_) => Err(WgpuError::UnsupportedFeature("Other pixel format")),
            PixelFormat::V4(c) => match c {
                PixelChannel::UNorm8 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::SNorm8 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::Rgba8Snorm,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::UNorm16 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::Rgba16Unorm,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::SNorm16 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::Rgba16Snorm,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::F16 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::Rgba16Float,
                    is_depth: false,
                    is_stencil: false,
                }),
                PixelChannel::F32 => Ok(WgpuPixelLayout {
                    format: wgpu::TextureFormat::Rgba32Float,
                    is_depth: false,
                    is_stencil: false,
                }),
                _ => Err(WgpuError::UnsupportedFeature("Other pixel format")),
            },
            _ => Err(WgpuError::UnsupportedFeature("Other pixel format")),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WgpuBufferType {
    VertexBuffer,
    InstanceBuffer,
    IndexBufferU16,
    IndexBufferU32,
    UniformBuffer,
    StorageBuffer,
}

#[derive(Debug)]
pub struct StoredTexture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub view_dim: wgpu::TextureViewDimension,
    pub options: WgpuLoadOptions,
    pub target_type: TextureTargetType,
    pub image_dim: [u32; 2],
    pub array_layers: u32,
}
impl StoredTexture {
    pub fn get_sample_type(&self, filterable: bool) -> wgpu::TextureSampleType {
        match self.target_type {
            TextureTargetType::None => wgpu::TextureSampleType::Float { filterable },
            TextureTargetType::Color => wgpu::TextureSampleType::Float { filterable },
            TextureTargetType::Depth => wgpu::TextureSampleType::Depth,
            // These two cannot be sampled? Confirm this.
            TextureTargetType::Stencil => wgpu::TextureSampleType::Float { filterable },
            TextureTargetType::DepthStencil => wgpu::TextureSampleType::Float { filterable },
        }
    }
}

#[derive(Debug)]
pub struct StoredTextureOffset {
    pub src: StoredData<Wgpu>,
    pub offset: Offset,
    pub view: wgpu::TextureView,
    pub view_dim: wgpu::TextureViewDimension,
}

#[derive(Clone, Copy, Debug)]
pub struct Offset {
    start: usize,
    end: Option<usize>,
}
impl Offset {
    pub fn single(index: usize) -> Self {
        Self {
            start: index,
            end: None,
        }
    }
    pub fn range(start: usize, end: usize) -> Self {
        Self {
            start,
            end: Some(end),
        }
    }
    pub fn single_at(&self, offset: usize) -> Result<Self, WgpuError> {
        if offset >= self.len() {
            Err(WgpuError::IndexOutOfBounds(offset))
        } else {
            Ok(Self::single(self.start + offset))
        }
    }
    pub fn range_at(&self, start_offset: usize, end_offset: usize) -> Result<Self, WgpuError> {
        let start_idx = self.start + start_offset;
        let end_idx = self.start + end_offset;
        if start_idx > end_idx {
            return Err(WgpuError::InvalidRange(start_offset, end_offset));
        }

        if end_idx > self.get_end() {
            Err(WgpuError::RangeOutOfBounds(
                start_offset,
                end_offset - start_offset,
            ))
        } else {
            Ok(Self::range(start_idx, end_idx))
        }
    }

    pub fn is_single(&self) -> bool {
        self.end.is_none()
    }
    pub fn get_start(&self) -> usize {
        self.start
    }
    pub fn get_end(&self) -> usize {
        self.end.unwrap_or(self.start + 1)
    }
    pub fn len(&self) -> usize {
        match self.end {
            Some(end) => end - self.start,
            None => 1,
        }
    }
}

#[derive(Debug)]
pub enum WgpuStoredValue {
    SurfaceTexture,
    Texture(StoredTexture),
    TextureOffset(StoredTextureOffset),
    Sampler(wgpu::Sampler, wgpu::SamplerBindingType),
    Program(ProgramType, wgpu::ShaderModule, Option<String>),
    RenderRanges(pgfx::RenderRanges),
    ComputeWorkgroup(pgfx::ComputeWorkgroup),
    Buffer(StoredBuffer),
    BufferOffset(StoredData<Wgpu>, Offset),
}
impl WgpuStoredValue {
    pub(crate) fn placeholder_value() -> Self {
        WgpuStoredValue::SurfaceTexture
    }
}

#[derive(Debug)]
pub struct StoredBuffer {
    pub(crate) buffer_type: WgpuBufferType,
    pub(crate) buffer: wgpu::Buffer,
    pub(crate) usages: wgpu::BufferUsages,
    pub(crate) struct_layout: Option<&'static pgfx::StructLayout>,
    pub(crate) len: usize,
    // For most buffers, this will be the struct layout size, but for uniform buffers, this will be the padded size.
    pub(crate) aligned_size: usize,
}

#[derive(Debug)]
pub struct WgpuSendStoredValue;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TextureTargetType {
    None,
    Color,
    Depth,
    Stencil,
    DepthStencil,
}
impl TextureTargetType {
    pub(crate) fn supports_depth(&self) -> bool {
        match self {
            TextureTargetType::Depth | TextureTargetType::DepthStencil => true,
            _ => false,
        }
    }
    pub(crate) fn supports_stencil(&self) -> bool {
        match self {
            TextureTargetType::Stencil | TextureTargetType::DepthStencil => true,
            _ => false,
        }
    }
}
