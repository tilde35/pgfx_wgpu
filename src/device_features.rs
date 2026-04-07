use crate::Wgpu;
use pgfx::Device;

pub trait DeviceFeatures {
    fn downlevel_capabilities(&self) -> wgpu::DownlevelCapabilities;
    fn features(&self) -> wgpu::Features;
    fn limits(&self) -> wgpu::Limits;
}
impl DeviceFeatures for Device<Wgpu> {
    fn downlevel_capabilities(&self) -> wgpu::DownlevelCapabilities {
        self.internal(|d| d.adapter.get_downlevel_capabilities())
    }

    fn features(&self) -> wgpu::Features {
        self.internal(|d| d.device.features())
    }

    fn limits(&self) -> wgpu::Limits {
        self.internal(|d| d.device.limits())
    }
}
