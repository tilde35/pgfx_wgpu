use crate::Wgpu;
use pgfx::*;

pub struct WgpuFrameInstance {
    // Texture to write to for this frame. If None, the frame should be skipped.
    pub(crate) texture: Option<(wgpu::SurfaceTexture, wgpu::TextureView)>,
    pub(crate) command_encoder: Option<wgpu::CommandEncoder>,
}
impl WgpuFrameInstance {
    pub(crate) fn begin_frame<'surface>(
        d: &mut crate::device::WgpuDeviceInstance,
        surface: &'surface mut crate::surface::WgpuSurfaceInstance,
    ) -> Result<Self, crate::error::WgpuError> {
        let texture = surface.get_current_texture(d);

        match texture {
            Some(texture) => {
                let command_encoder = d
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });

                let texture_view = texture
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());

                Ok(Self {
                    texture: Some((texture, texture_view)),
                    command_encoder: Some(command_encoder),
                })
            }
            None => {
                // No texture, this means the frame should be skipped (ex. occluded window)
                Ok(Self {
                    texture: None,
                    command_encoder: None,
                })
            }
        }
    }

    pub(crate) fn end_frame<'surface>(
        &mut self,
        d: &mut crate::device::WgpuDeviceInstance,
        _surface: &'surface mut crate::surface::WgpuSurfaceInstance,
        _dropped_without_finish: bool,
    ) -> Result<(), crate::error::WgpuError> {
        if let Some((frame, _)) = self.texture.take() {
            {
                let command_encoder = self
                    .command_encoder
                    .take()
                    .expect("Command encoder should exist if texture exists.");

                d.queue.submit(std::iter::once(command_encoder.finish()));
            }

            frame.present();
        } else {
            // No texture, this means the frame was skipped (ex. occluded window)
        }
        d.storage.flush_deletes();
        Ok(())
    }
}
impl BackendFrameInstance<Wgpu> for WgpuFrameInstance {
    fn render_target(
        &mut self,
        device: &mut <Wgpu as Backend>::DeviceInstance,
        _surface: &mut <Wgpu as Backend>::SurfaceInstance,
    ) -> Result<Stored<Wgpu, Texture<Srgba, 2>>, <Wgpu as Backend>::Error> {
        let v = device
            .storage
            .store(crate::data::WgpuStoredValue::SurfaceTexture);
        Ok(unsafe { v.unchecked_cast() })
    }

    fn named_target<P: PixelType<Wgpu>>(
        &mut self,
        device: &mut <Wgpu as Backend>::DeviceInstance,
        surface: &mut <Wgpu as Backend>::SurfaceInstance,
        name: &str,
        usage: <Wgpu as Backend>::LoadOptions,
    ) -> Result<Stored<Wgpu, Texture<P, 2>>, <Wgpu as Backend>::Error> {
        let sz = surface.window.inner_size();
        let sz = [sz.width.max(1), sz.height.max(1)];

        if surface.named_targets_size != sz {
            surface.named_targets.clear();
            surface.named_targets_size = sz;
        }

        if let Some(existing) = surface.named_targets.get(name) {
            // TODO! This should check that the existing texture is the right format
            return Ok(unsafe { existing.clone().unchecked_cast() });
        }

        let result = device.load_texture_data(<TextureData<P>>::AllocTexture2d(sz), usage)?;
        surface.named_targets.insert(name.into(), result.clone());

        // SAFETY: The texture returned from load_texture_data is guaranteed to be a Texture<P, 2>
        Ok(unsafe { result.unchecked_cast() })
    }

    fn discard_named_targets(
        &mut self,
        _device: &mut <Wgpu as Backend>::DeviceInstance,
        surface: &mut <Wgpu as Backend>::SurfaceInstance,
    ) -> Result<(), <Wgpu as Backend>::Error> {
        surface.named_targets.clear();
        Ok(())
    }
}
