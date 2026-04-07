use crate::{Wgpu, data::WgpuStoredValue, pipeline::WgpuBindGroupWithOffsets};
use pgfx::*;

#[derive(Debug)]
pub enum ParameterSource {
    StoredValue(StoredData<Wgpu>),
    DynamicParameter(usize),
}
impl ParameterSource {
    pub(crate) fn get_value<'a>(
        &'a self,
        dyn_params: &'a [(StoredData<Wgpu>, ParameterAccessMode)],
    ) -> &'a StoredData<Wgpu> {
        match self {
            ParameterSource::StoredValue(sv) => sv,
            ParameterSource::DynamicParameter(index) => &dyn_params[*index].0,
        }
    }
}

#[derive(Debug)]
pub struct BindGroupParameter {
    pub binding: u32,
    pub source: ParameterSource,
}
impl BindGroupParameter {
    pub(crate) fn create_bind_group(
        d: &mut crate::device::WgpuDeviceInstance,
        dyn_params: &[(StoredData<Wgpu>, ParameterAccessMode)],
        bind_group_params: &[Self],
        bind_group_layout: &wgpu::BindGroupLayout,
    ) -> Result<WgpuBindGroupWithOffsets, crate::error::WgpuError> {
        let mut entries = Vec::new();
        let mut buffer_offsets = Vec::new();

        for p in bind_group_params.iter() {
            let v = p.source.get_value(dyn_params);

            let (stored_value, len) = match d.storage.get(v) {
                WgpuStoredValue::BufferOffset(src, i) => {
                    let src_value = d.storage.get(src);
                    let aligned_offset = match src_value {
                        WgpuStoredValue::Buffer(b) => b.aligned_size,
                        _ => unreachable!(),
                    };
                    buffer_offsets.push((i.get_start() * aligned_offset) as u32);
                    (src_value, Some(i.len()))
                }
                n => (n, None),
            };

            match stored_value {
                WgpuStoredValue::SurfaceTexture
                | WgpuStoredValue::Program(..)
                | WgpuStoredValue::RenderRanges(..)
                | WgpuStoredValue::ComputeWorkgroup(..) => {
                    return Err(crate::error::WgpuError::GeneralError(
                        "Unsupported bind group parameter type.".into(),
                    ));
                }
                WgpuStoredValue::Texture(t) => {
                    entries.push(wgpu::BindGroupEntry {
                        binding: p.binding,
                        resource: wgpu::BindingResource::TextureView(&t.view),
                    });
                }
                WgpuStoredValue::TextureOffset(_o) => {
                    // TODO!
                    todo!();
                }
                WgpuStoredValue::Sampler(sampler, _t) => {
                    entries.push(wgpu::BindGroupEntry {
                        binding: p.binding,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    });
                }
                WgpuStoredValue::Buffer(b, ..) => {
                    let resource = match len {
                        Some(len) => wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &b.buffer,
                            offset: 0,
                            size: std::num::NonZero::new(
                                (len * b.aligned_size) as wgpu::BufferAddress,
                            ),
                        }),
                        None => b.buffer.as_entire_binding(),
                    };

                    match b.buffer_type {
                        crate::data::WgpuBufferType::VertexBuffer
                        | crate::data::WgpuBufferType::InstanceBuffer => {
                            entries.push(wgpu::BindGroupEntry {
                                binding: p.binding,
                                resource,
                            });
                        }
                        crate::data::WgpuBufferType::IndexBufferU16
                        | crate::data::WgpuBufferType::IndexBufferU32 => {
                            return Err(crate::error::WgpuError::GeneralError(
                                "Not a uniform/storage buffer.".into(),
                            ));
                        }
                        crate::data::WgpuBufferType::UniformBuffer => {
                            entries.push(wgpu::BindGroupEntry {
                                binding: p.binding,
                                resource,
                            });
                        }
                        crate::data::WgpuBufferType::StorageBuffer => {
                            entries.push(wgpu::BindGroupEntry {
                                binding: p.binding,
                                resource,
                            });
                        }
                    }
                }
                WgpuStoredValue::BufferOffset(..) => {
                    unreachable!(); // This should have been handled above
                }
            }
        }

        let g = d.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bind_group_layout,
            entries: &entries,
        });

        Ok(WgpuBindGroupWithOffsets {
            bind_group: g,
            buffer_offsets,
        })
    }
}
