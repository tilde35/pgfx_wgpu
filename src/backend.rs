use crate::WgpuError;
use pgfx::*;

pub struct WgpuInit {
    pub window: std::sync::Arc<winit::window::Window>,
    pub power_preference: wgpu::PowerPreference,
    pub srgb_swapchain: bool,
    pub present_mode: wgpu::PresentMode,
    pub optional_features: wgpu::Features,
    pub required_features: wgpu::Features,
    pub required_limits: wgpu::Limits,
    pub(crate) preconfigured_adapter: Option<WgpuAdapterSetup>,
}
impl WgpuInit {
    pub fn new(window: std::sync::Arc<winit::window::Window>) -> Self {
        Self {
            window,
            power_preference: wgpu::PowerPreference::HighPerformance,
            srgb_swapchain: true,
            present_mode: wgpu::PresentMode::AutoVsync,
            optional_features: wgpu::Features::empty(),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            preconfigured_adapter: None,
        }
    }

    pub async fn init_adapter(&mut self) -> Result<(), WgpuError> {
        self.preconfigured_adapter = Some(WgpuAdapterSetup::init_adapter(self).await?);
        Ok(())
    }
}

pub struct WgpuAdapterSetup {
    pub(crate) instance: wgpu::Instance,
    pub(crate) adapter: wgpu::Adapter,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) window: std::sync::Arc<winit::window::Window>,
    // SAFETY: This surface can only be static due to the fact that the `window` is being kept alive.
    pub(crate) unchecked_surface: wgpu::Surface<'static>,
}
impl WgpuAdapterSetup {
    async fn init_adapter(init: &WgpuInit) -> Result<Self, WgpuError> {
        let instance_descriptor = wgpu::InstanceDescriptor::new_with_display_handle_from_env(
            Box::new(init.window.clone()),
        );
        let instance = wgpu::Instance::new(instance_descriptor);

        // let static_window: &'static winit::window::Window = unsafe {
        //     let ptr = init.window.as_ref() as *const winit::window::Window;
        //     &*ptr
        // };
        let static_window = &init.window;

        let mut surface = None;
        if cfg!(target_arch = "wasm32") {
            // On wasm we require a surface to be able to request an adapter, so we create it immediately.
            surface = Some(instance.create_surface(static_window).map_err(|e| {
                WgpuError::GeneralError(format!("Failed to create a surface: {}", e))
            })?);
        }

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: init.power_preference,
                compatible_surface: surface.as_ref(),
                force_fallback_adapter: false,
            })
            .await
            .map_err(|e| {
                WgpuError::GeneralError(format!("Failed to find a suitable GPU adapter: {}", e))
            })?;

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: None,
                required_features: (init.optional_features & adapter.features())
                    | init.required_features,
                required_limits: init.required_limits.clone(),
                ..Default::default()
            })
            .await
            .map_err(|e| {
                WgpuError::GeneralError(format!("Failed to create a GPU device: {}", e))
            })?;

        let surface = match surface {
            Some(s) => s,
            None => instance.create_surface(static_window).map_err(|e| {
                WgpuError::GeneralError(format!("Failed to create a surface: {}", e))
            })?,
        };

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            window: init.window.clone(),
            // SAFETY: This surface can only be static due to the fact that the `window` is being kept alive.
            unchecked_surface: unsafe { std::mem::transmute(surface) },
        })
    }
}

pub struct Wgpu;
impl Backend for Wgpu {
    type InitializationData = WgpuInit;
    type DeviceInstance = crate::device::WgpuDeviceInstance;
    type SendDeviceInstance = crate::device::WgpuSendDeviceInstance;
    type SurfaceInstance = crate::surface::WgpuSurfaceInstance;
    type FrameInstance = crate::frame::WgpuFrameInstance;
    type ComputePassInstance = crate::pipeline::WgpuComputePassInstance;
    type RenderPassInstance = crate::pipeline::WgpuRenderPassInstance;
    type PipelineBuilder<'ctxt> = crate::pipeline::WgpuPipelineBuilder<'ctxt>;
    type StoredValue = crate::data::WgpuStoredValue;
    type SendStoredValue = crate::data::WgpuSendStoredValue;
    type CompiledPipeline = crate::pipeline::WgpuCompiledPipeline;
    type LoadOptions = crate::data::WgpuLoadOptions;
    type PixelLayout = crate::data::WgpuPixelLayout;
    type Error = crate::error::WgpuError;

    fn deleted_value() -> Self::StoredValue {
        crate::data::WgpuStoredValue::placeholder_value()
    }

    fn error_unsupported(feature: &'static str) -> Self::Error {
        crate::error::WgpuError::UnsupportedFeature(feature)
    }

    fn error_single_value_only() -> Self::Error {
        crate::error::WgpuError::SingleValueOnly
    }

    fn default_load_options() -> Self::LoadOptions {
        Default::default()
    }

    fn create_device_and_surface(
        init: Self::InitializationData,
        storage: MemoryStorage<Self>,
    ) -> Result<(Self::DeviceInstance, Self::SurfaceInstance), Self::Error> {
        crate::device::WgpuDeviceInstance::new_with_surface(init, storage)
    }

    fn create_background_loader(
        d: &mut Self::DeviceInstance,
    ) -> Result<Self::SendDeviceInstance, Self::Error> {
        crate::device::WgpuSendDeviceInstance::new(d)
    }

    fn begin_frame<'surface>(
        d: &mut Self::DeviceInstance,
        surface: &'surface mut Self::SurfaceInstance,
    ) -> Result<Self::FrameInstance, Self::Error> {
        crate::frame::WgpuFrameInstance::begin_frame(d, surface)
    }

    fn end_frame<'surface>(
        d: &mut Self::DeviceInstance,
        surface: &'surface mut Self::SurfaceInstance,
        mut frame: Self::FrameInstance,
        dropped_without_finish: bool,
    ) -> Result<(), Self::Error> {
        frame.end_frame(d, surface, dropped_without_finish)
    }

    fn begin_render_pass<'surface, 'frame, 'nested>(
        d: &mut Self::DeviceInstance,
        surface: &'surface mut Self::SurfaceInstance,
        frame: &'frame mut Self::FrameInstance,
        nested: NestedPass<'nested, Self>,
        targets: Vec<(StoredData<Self>, RenderTargetClear)>,
    ) -> Result<Self::RenderPassInstance, Self::Error> {
        crate::pipeline::WgpuRenderPassInstance::begin_render_pass(
            d, surface, frame, nested, targets,
        )
    }

    fn end_render_pass<'surface, 'frame>(
        d: &mut Self::DeviceInstance,
        surface: &'surface mut Self::SurfaceInstance,
        frame: &'frame mut Self::FrameInstance,
        render_pass: Self::RenderPassInstance,
        dropped_without_finish: bool,
    ) -> Result<(), Self::Error> {
        render_pass.end_render_pass(d, surface, frame, dropped_without_finish)
    }

    fn run_render_pipeline<'surface, 'frame>(
        d: &mut Self::DeviceInstance,
        surface: &'surface mut Self::SurfaceInstance,
        frame: &'frame mut Self::FrameInstance,
        render_pass: &mut Self::RenderPassInstance,
        pipeline: &mut Self::CompiledPipeline,
        dyn_params: &[(StoredData<Self>, ParameterAccessMode)],
    ) -> Result<(), Self::Error> {
        render_pass.run_render_pipeline(d, surface, frame, pipeline, dyn_params)
    }

    fn begin_compute_pass<'surface, 'frame, 'nested>(
        d: &mut Self::DeviceInstance,
        surface: &'surface mut Self::SurfaceInstance,
        frame: &'frame mut Self::FrameInstance,
        nested: NestedPass<'nested, Self>,
    ) -> Result<Self::ComputePassInstance, Self::Error> {
        crate::pipeline::WgpuComputePassInstance::begin_compute_pass(d, surface, frame, nested)
    }

    fn end_compute_pass<'surface, 'frame>(
        d: &mut Self::DeviceInstance,
        surface: &'surface mut Self::SurfaceInstance,
        frame: &'frame mut Self::FrameInstance,
        compute_pass: Self::ComputePassInstance,
        dropped_without_finish: bool,
    ) -> Result<(), Self::Error> {
        compute_pass.end_compute_pass(d, surface, frame, dropped_without_finish)
    }

    fn run_compute_pipeline<'surface, 'frame>(
        d: &mut Self::DeviceInstance,
        surface: &'surface mut Self::SurfaceInstance,
        frame: &'frame mut Self::FrameInstance,
        compute_pass: &mut Self::ComputePassInstance,
        pipeline: &mut Self::CompiledPipeline,
        dyn_params: &[(StoredData<Self>, ParameterAccessMode)],
    ) -> Result<(), Self::Error> {
        compute_pass.run_compute_pipeline(d, surface, frame, pipeline, dyn_params)
    }

    fn pixel_layout(p: PixelFormat) -> Result<Self::PixelLayout, Self::Error> {
        crate::data::WgpuPixelLayout::create_pixel_layout(p)
    }

    fn usage_flags_as_options(flags: UsageFlags) -> Result<Self::LoadOptions, Self::Error> {
        crate::data::WgpuLoadOptions::for_usage(flags)
    }
}
