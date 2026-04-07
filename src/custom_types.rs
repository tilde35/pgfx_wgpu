use crate::{Wgpu, WgpuError, data::WgpuStoredValue};
use pgfx::*;

#[derive(Clone, Debug)]
pub struct WgpuSampler(pub wgpu::SamplerDescriptor<'static>);
impl WgpuSampler {
    pub fn new_desc(sampler_desc: wgpu::SamplerDescriptor<'static>) -> Self {
        Self(sampler_desc)
    }

    pub fn new(minify_type: SamplerType, magnify_type: SamplerType, repeat: SamplerRepeat) -> Self {
        let mag_filter = match magnify_type {
            SamplerType::Nearest => wgpu::FilterMode::Nearest,
            SamplerType::Linear => wgpu::FilterMode::Linear,
            _ => {
                panic!("Unsupported magnification filter type.");
            }
        };
        let min_filter = match minify_type {
            SamplerType::Nearest => wgpu::FilterMode::Nearest,
            SamplerType::Linear => wgpu::FilterMode::Linear,
            _ => {
                panic!("Unsupported minification filter type.");
            }
        };
        let address_mode = match repeat {
            SamplerRepeat::Clamp => wgpu::AddressMode::ClampToEdge,
            SamplerRepeat::Repeat => wgpu::AddressMode::Repeat,
            SamplerRepeat::Mirror => wgpu::AddressMode::MirrorRepeat,
            _ => {
                panic!("Unsupported address mode.");
            }
        };
        let mut v = Self(Default::default());
        v.0.min_filter = min_filter;
        v.0.mag_filter = mag_filter;
        v.0.address_mode_u = address_mode;
        v.0.address_mode_v = address_mode;
        v.0.address_mode_w = address_mode;
        v
    }
    pub fn nearest_clamp() -> Self {
        Self::new(
            SamplerType::Nearest,
            SamplerType::Nearest,
            SamplerRepeat::Clamp,
        )
    }
    pub fn nearest_repeat() -> Self {
        Self::new(
            SamplerType::Nearest,
            SamplerType::Nearest,
            SamplerRepeat::Repeat,
        )
    }
    pub fn nearest_mirror() -> Self {
        Self::new(
            SamplerType::Nearest,
            SamplerType::Nearest,
            SamplerRepeat::Mirror,
        )
    }
    pub fn linear_clamp() -> Self {
        Self::new(
            SamplerType::Linear,
            SamplerType::Linear,
            SamplerRepeat::Clamp,
        )
    }
    pub fn linear_repeat() -> Self {
        Self::new(
            SamplerType::Linear,
            SamplerType::Linear,
            SamplerRepeat::Repeat,
        )
    }
    pub fn linear_mirror() -> Self {
        Self::new(
            SamplerType::Linear,
            SamplerType::Linear,
            SamplerRepeat::Mirror,
        )
    }

    pub fn with_comparison(self, compare: wgpu::CompareFunction) -> Self {
        let mut desc = self.0;
        desc.compare = Some(compare);
        Self(desc)
    }
}

impl pgfx::DeviceLoad<Wgpu> for WgpuSampler {
    type LoadAs = pgfx::Sampler;

    fn load(
        d: &mut <Wgpu as pgfx::Backend>::DeviceInstance,
        data: &[Self],
        options: <Wgpu as pgfx::Backend>::LoadOptions,
    ) -> Result<pgfx::Stored<Wgpu, Self::LoadAs>, <Wgpu as pgfx::Backend>::Error> {
        let _ = options;
        if data.len() != 1 {
            return Err(WgpuError::SingleValueOnly);
        }
        let def = &data[0].0;
        let s = d.device.create_sampler(def);
        let v = d.storage.store(WgpuStoredValue::Sampler(
            s,
            if def.compare.is_some() {
                wgpu::SamplerBindingType::Comparison
            } else {
                wgpu::SamplerBindingType::Filtering
            },
        ));
        Ok(unsafe { v.unchecked_cast() })
    }

    fn reload(
        d: &mut <Wgpu as pgfx::Backend>::DeviceInstance,
        data: &[Self],
        dest: &pgfx::Stored<Wgpu, Self::LoadAs>,
    ) -> Result<(), <Wgpu as pgfx::Backend>::Error> {
        let _ = (d, data, dest);
        Err(WgpuError::UnsupportedFeature("Comparison sampler reload"))
    }

    fn load_sendable(
        d: &mut <Wgpu as pgfx::Backend>::SendDeviceInstance,
        data: &[Self],
        options: <Wgpu as pgfx::Backend>::LoadOptions,
    ) -> Result<pgfx::StoredSend<Wgpu, Self::LoadAs>, <Wgpu as pgfx::Backend>::Error> {
        let _ = (d, data, options);
        Err(WgpuError::UnsupportedFeature("Sendable shader"))
    }
}
