use crate::WgpuError;

pub fn download_buffer(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    size: wgpu::BufferAddress,
) -> Result<Vec<u8>, WgpuError> {
    if size == 0 {
        return Ok(Vec::new());
    }

    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Buffer Download Buffer"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Buffer Download Encoder"),
    });

    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, size);
    queue.submit(Some(encoder.finish()));

    let buffer_slice = staging.slice(..);
    buffer_slice.map_async(wgpu::MapMode::Read, |_| ());
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| WgpuError::GeneralError(format!("Failed to poll device: {:?}", e)))?;

    let data = buffer_slice.get_mapped_range().to_vec();
    staging.unmap();

    Ok(data)
}

pub fn download_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    texture_size: wgpu::Extent3d,
    format: wgpu::TextureFormat,
) -> Result<(Vec<u8>, usize), WgpuError> {
    let bytes_per_pixel = match format {
        wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => 4,
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => 4,
        _ => {
            return Err(WgpuError::UnsupportedFeature(
                "Unsupported texture format".into(),
            ));
        }
    };

    let bytes_per_row = bytes_per_pixel * texture_size.width;

    let aligned_bytes_per_row = ((bytes_per_row + wgpu::COPY_BYTES_PER_ROW_ALIGNMENT - 1)
        / wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;

    let buffer_size = (texture_size.height * aligned_bytes_per_row) as wgpu::BufferAddress;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Texture Download Buffer"),
        size: buffer_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Texture Download Encoder"),
    });

    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(aligned_bytes_per_row),
                rows_per_image: Some(texture_size.height),
            },
        },
        texture_size,
    );

    queue.submit(Some(encoder.finish()));

    // Synchronous map
    let buffer_slice = buffer.slice(..);

    // Buffer handling based on mipmap example:
    // We can ignore the callback as we're about to wait for the device.
    buffer_slice.map_async(wgpu::MapMode::Read, |_| ());
    // Wait for device to be done rendering mipmaps
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| WgpuError::GeneralError(format!("Failed to poll device: {:?}", e)))?;
    // This is guaranteed to be ready.
    let data = buffer_slice.get_mapped_range().to_vec();
    buffer.unmap();

    Ok((data, aligned_bytes_per_row as usize))
}
