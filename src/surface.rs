use crate::Wgpu;
use std::collections::HashMap;
use pgfx::StoredData;

pub struct WgpuSurfaceInstance {
    pub(crate) window: std::sync::Arc<winit::window::Window>,
    surface: wgpu::Surface<'static>,
    surface_size: winit::dpi::PhysicalSize<u32>,
    srgb_swapchain: bool,
    present_mode: wgpu::PresentMode,
    pub(crate) named_targets: HashMap<String, StoredData<Wgpu>>,
    pub(crate) named_targets_size: [u32; 2],
    pub(crate) surface_format: wgpu::TextureFormat,
}
impl WgpuSurfaceInstance {
    pub(crate) fn new<'window>(
        window: &'window std::sync::Arc<winit::window::Window>,
        surface: wgpu::Surface<'window>,
        srgb_swapchain: bool,
        present_mode: wgpu::PresentMode,
    ) -> Self {
        Self {
            window: window.clone(),
            surface_size: window.inner_size(),
            surface: unsafe {
                // SAFETY: The surface is tied to the window, and the window is stored in this struct.
                // As long as this struct is alive, the window (and thus the surface) will be valid.
                std::mem::transmute::<wgpu::Surface<'window>, wgpu::Surface<'static>>(surface)
            },
            srgb_swapchain,
            named_targets: HashMap::default(),
            named_targets_size: [0, 0],
            surface_format: wgpu::TextureFormat::Bgra8UnormSrgb, // This will be overridden in configure_surface
            present_mode,
        }
    }

    pub(crate) fn configure_surface(&mut self, d: &crate::device::WgpuDeviceInstance) {
        let cfg = self.surface_config(&d.adapter);
        self.surface_format = cfg.format;
        self.surface_size = self.window.inner_size();
        self.surface.configure(&d.device, &cfg);
    }

    pub(crate) fn surface_config(&self, adapter: &wgpu::Adapter) -> wgpu::SurfaceConfiguration {
        let sz = self.window.inner_size();
        let width = sz.width.max(1);
        let height = sz.height.max(1);

        // Get the default configuration,
        let mut config = self
            .surface
            .get_default_config(adapter, width, height)
            .expect("Surface isn't supported by the adapter.");
        config.present_mode = self.present_mode;
        if self.srgb_swapchain {
            // Not all platforms (WebGPU) support sRGB swapchains, so we need to use view formats
            let view_format = config.format.add_srgb_suffix();
            config.view_formats.push(view_format);
        } else {
            // All platforms support non-sRGB swapchains, so we can just use the format directly.
            let format = config.format.remove_srgb_suffix();
            config.format = format;
            config.view_formats.push(format);
        };
        config.desired_maximum_frame_latency = 3;
        config
    }

    pub(crate) fn get_current_texture(
        &mut self,
        d: &crate::device::WgpuDeviceInstance,
    ) -> Option<wgpu::SurfaceTexture> {
        use wgpu::CurrentSurfaceTexture;

        if self.surface_size != self.window.inner_size() {
            self.configure_surface(d);
        }

        match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) => Some(frame),
            // If we timed out or the window is occluded, skip this frame:
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => None,
            // If the surface is outdated or suboptimal, reconfigure and retry.
            CurrentSurfaceTexture::Suboptimal(_) | CurrentSurfaceTexture::Outdated => {
                self.surface
                    .configure(&d.device, &self.surface_config(&d.adapter));
                match self.surface.get_current_texture() {
                    CurrentSurfaceTexture::Success(frame)
                    | CurrentSurfaceTexture::Suboptimal(frame) => Some(frame),
                    other => panic!("Failed to acquire next surface texture: {other:?}"),
                }
            }
            CurrentSurfaceTexture::Validation => {
                unreachable!("No error scope registered, so validation errors will panic")
            }
            // If the surface is lost, recreate and reconfigure it.
            CurrentSurfaceTexture::Lost => {
                let surface = d.instance.create_surface(&self.window).unwrap();
                // SAFETY: The surface is tied to the window, and the window is stored in this struct.
                self.surface = unsafe {
                    std::mem::transmute::<wgpu::Surface<'_>, wgpu::Surface<'static>>(surface)
                };
                self.surface
                    .configure(&d.device, &self.surface_config(&d.adapter));
                match self.surface.get_current_texture() {
                    CurrentSurfaceTexture::Success(frame)
                    | CurrentSurfaceTexture::Suboptimal(frame) => Some(frame),
                    other => panic!("Failed to acquire next surface texture: {other:?}"),
                }
            }
        }
    }
}
