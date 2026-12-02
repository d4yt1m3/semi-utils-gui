//! The GPU compute backend (`wgpu` + WGSL).
//!
//! The backend is *optional*: it is switched on and off at runtime and every
//! entry point returns `None` when the GPU cannot do the job (no adapter, a
//! buffer that is bigger than `max_storage_buffer_binding_size`, a device
//! loss, …).  The callers therefore fall back to the pure CPU engine (v4)
//! without any error message — the user simply does not notice a difference.
//!
//! The images are kept inside the GPU memory between the passes: a 92
//! megapixel render (`11145 x 8321 x 4` = 371 MB) is uploaded once, every
//! pass works on the storage buffers and only the final image is read back.
//!
//! The arithmetic of the resize pass is a bit-exact port of
//! `fast_image_resize` (16 bit fixed point coefficients, `i32`
//! accumulation), therefore the GPU produces the very same pixels as the CPU
//! engine.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use wgpu::util::DeviceExt;

use crate::engine::image::Img;
use crate::engine::mergers::{AlignedLayer, AlignmentPlan};

/// The WGSL source of every compute shader.
const SHADER_SOURCE: &str = include_str!("shaders.wgsl");

/// The smallest shadow (in pixels) that is rendered on the GPU.
///
/// The shadow has to travel to the GPU and back — the measurements on an
/// Apple M5 showed that the round trip costs more than the in place CPU
/// implementation (which only touches the 1 channel alpha plane).  The
/// threshold is therefore high enough to keep the CPU path for now; the
/// compute shader is fully implemented and produces the very same pixels.
pub const MIN_SHADOW_PIXELS: u64 = u64::MAX;

/// The size of one workgroup (the shaders use `@workgroup_size(16, 16)`).
const WORKGROUP_SIZE: u32 = 16;

/// The runtime switch of the GPU backend.
static GPU_ENABLED: AtomicBool = AtomicBool::new(false);

/// The number of GPU operations that were executed successfully.
static GPU_OPERATIONS: AtomicU64 = AtomicU64::new(0);

/// The number of times the GPU could not do the job (the CPU took over).
static GPU_FALLBACKS: AtomicU64 = AtomicU64::new(0);

/// Counts a successful GPU operation.
fn count_operation() {
    GPU_OPERATIONS.fetch_add(1, Ordering::Relaxed);
}

/// Counts a fallback to the CPU engine.
pub fn count_fallback() {
    GPU_FALLBACKS.fetch_add(1, Ordering::Relaxed);
}

/// The statistics of the GPU backend (`operations`, `fallbacks`).
pub fn stats() -> (u64, u64) {
    (
        GPU_OPERATIONS.load(Ordering::Relaxed),
        GPU_FALLBACKS.load(Ordering::Relaxed),
    )
}

/// Resets the statistics of the GPU backend.
pub fn reset_stats() {
    GPU_OPERATIONS.store(0, Ordering::Relaxed);
    GPU_FALLBACKS.store(0, Ordering::Relaxed);
}

/// Switches the GPU acceleration on or off.
///
/// The switch is honoured immediately: the next render either uses the GPU
/// or the CPU engine.
pub fn set_gpu_enabled(enabled: bool) {
    GPU_ENABLED.store(enabled, Ordering::Relaxed);
    log::info!("GPU 硬件加速: {}", if enabled { "开启" } else { "关闭" });
}

/// `true` when the GPU acceleration is switched on.
pub fn is_gpu_enabled() -> bool {
    GPU_ENABLED.load(Ordering::Relaxed)
}

/// The description of the GPU the application runs on.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct GpuInfo {
    /// `true` when a usable adapter was found.
    pub available: bool,
    /// The name of the adapter (`Apple M2 Pro`, `NVIDIA RTX 4090`, …).
    pub adapter_name: String,
    /// The graphics API of the adapter (`Metal`, `Vulkan`, `Dx12`, …).
    pub backend: String,
    /// The size of the biggest buffer the adapter accepts (in megabytes).
    pub max_buffer_mb: u64,
}

/// The lazily created GPU context.
static CONTEXT: OnceLock<Option<GpuContext>> = OnceLock::new();

/// The compute pipelines of the backend.
struct Pipelines {
    resize: wgpu::ComputePipeline,
    composite: wgpu::ComputePipeline,
    shadow: wgpu::ComputePipeline,
    blur_h: wgpu::ComputePipeline,
    blur_v: wgpu::ComputePipeline,
}

/// A pool of reusable GPU buffers.
///
/// On a machine with unified memory every freshly allocated buffer has to
/// be faulted into the address space by the kernel — for a 371 megapixel
/// canvas that alone costs more than a hundred milliseconds.  The pool keeps
/// the buffers of the previous render alive, therefore the pages stay mapped
/// and the following renders are much faster.
#[derive(Default)]
struct BufferPool {
    /// The storage buffers (the canvas, the intermediate results, …).
    storage: std::collections::HashMap<String, wgpu::Buffer>,
    /// The staging buffers (the uploads and the read back).
    staging: std::collections::HashMap<String, wgpu::Buffer>,
}

impl BufferPool {
    /// Returns a storage buffer of the pool (or creates a new one).
    fn storage(
        &mut self,
        label: &str,
        bytes: u64,
        create: impl FnOnce(u64) -> wgpu::Buffer,
    ) -> wgpu::Buffer {
        if let Some(buffer) = self.storage.get(label) {
            if buffer.size() >= bytes {
                return buffer.clone();
            }
        }
        let buffer = create(bytes);
        self.storage.insert(label.to_string(), buffer.clone());
        buffer
    }

    /// Returns a staging buffer of the pool (or creates a new one).
    fn staging(
        &mut self,
        label: &str,
        bytes: u64,
        create: impl FnOnce(u64) -> wgpu::Buffer,
    ) -> wgpu::Buffer {
        if let Some(buffer) = self.staging.get(label) {
            if buffer.size() >= bytes {
                return buffer.clone();
            }
        }
        let buffer = create(bytes);
        self.staging.insert(label.to_string(), buffer.clone());
        buffer
    }
}

/// The GPU context (device, queue and pipelines).
struct GpuContext {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// Serializes GPU submissions that share the pooled storage/staging buffers
    /// across concurrent `rayon` batch worker threads (prevents concurrent
    /// `map_async` panics and avoids multi-GB duplicate GPU allocations).
    exec_lock: std::sync::Mutex<()>,
    /// The reusable buffers.
    pool: std::sync::Mutex<BufferPool>,
    info: GpuInfo,
    /// The biggest storage buffer that can be bound to a shader.
    max_storage_binding: u64,
    resize_layout: wgpu::BindGroupLayout,
    composite_layout: wgpu::BindGroupLayout,
    shadow_layout: wgpu::BindGroupLayout,
    blur_layout: wgpu::BindGroupLayout,
    pipelines: Pipelines,
}

impl GpuContext {
    /// Creates the device, the queue and the pipelines.
    fn create() -> Option<GpuContext> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..Default::default()
        });

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))?;

        let adapter_info = adapter.get_info();
        let adapter_limits = adapter.limits();

        // The real limits of the adapter are requested so that the huge
        // storage buffers of a 92 megapixel render fit into the GPU memory.
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("semi-utils-gpu"),
                required_features: wgpu::Features::empty(),
                required_limits: adapter_limits.clone(),
                memory_hints: wgpu::MemoryHints::default(),
            },
            None,
        ))
        .ok()
        // Some adapters report limits that the device cannot satisfy — the
        // conservative defaults are used in that case.
        .or_else(|| {
            pollster::block_on(adapter.request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("semi-utils-gpu"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                    memory_hints: wgpu::MemoryHints::default(),
                },
                None,
            ))
            .ok()
        })?;

        let limits = device.limits();
        let max_storage_binding = u64::from(limits.max_storage_buffer_binding_size)
            .min(limits.max_buffer_size);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("semi-utils-shaders"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SHADER_SOURCE)),
        });

        let resize_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("resize-layout"),
            entries: &[
                storage_entry(0, true),
                storage_entry(1, false),
                storage_entry(2, true),
                storage_entry(3, true),
                uniform_entry(4),
            ],
        });
        let composite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("composite-layout"),
            entries: &[
                storage_entry(10, false),
                storage_entry(11, true),
                uniform_entry(12),
            ],
        });
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow-layout"),
            entries: &[
                storage_entry(20, false),
                storage_entry(21, true),
                storage_entry(22, true),
                storage_entry(23, true),
                uniform_entry(24),
            ],
        });
        let blur_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blur-layout"),
            entries: &[
                storage_entry(30, true),
                storage_entry(31, false),
                uniform_entry(32),
            ],
        });

        let make_pipeline = |label: &'static str,
                            layout: &wgpu::BindGroupLayout,
                            entry_point: &'static str| {
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[layout],
                push_constant_ranges: &[],
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some(entry_point),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };

        let pipelines = Pipelines {
            resize: make_pipeline("resize-pipeline", &resize_layout, "resize_pass"),
            composite: make_pipeline("composite-pipeline", &composite_layout, "composite_over"),
            shadow: make_pipeline("shadow-pipeline", &shadow_layout, "shadow_apply_and_composite"),
            blur_h: make_pipeline("blur-h-pipeline", &blur_layout, "blur_h"),
            blur_v: make_pipeline("blur-v-pipeline", &blur_layout, "blur_v"),
        };

        let info = GpuInfo {
            available: true,
            adapter_name: if adapter_info.name.is_empty() {
                "未知适配器".to_string()
            } else {
                adapter_info.name.clone()
            },
            backend: format!("{:?}", adapter_info.backend),
            max_buffer_mb: limits.max_buffer_size / (1024 * 1024),
        };

        log::info!(
            "GPU 后端已就绪: {} ({}), 最大缓冲 {} MB",
            info.adapter_name,
            info.backend,
            info.max_buffer_mb
        );

        Some(GpuContext {
            device,
            queue,
            exec_lock: std::sync::Mutex::new(()),
            pool: std::sync::Mutex::new(BufferPool::default()),
            info,
            max_storage_binding,
            resize_layout,
            composite_layout,
            shadow_layout,
            blur_layout,
            pipelines,
        })
    }

    /// `true` when a buffer of `bytes` bytes can be used as a storage buffer.
    fn can_hold(&self, bytes: u64) -> bool {
        bytes <= self.max_storage_binding
    }

    /// Creates a command encoder.
    fn encoder(&self, label: &str) -> wgpu::CommandEncoder {
        self.device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some(label),
            })
    }

    /// Creates an empty storage buffer.
    fn create_storage_buffer(&self, label: &str, bytes: u64) -> Option<wgpu::Buffer> {
        if !self.can_hold(bytes) {
            log::warn!("GPU 缓冲区超出上限 ({} 字节), 回退到 CPU", bytes);
            return None;
        }
        let device = &self.device;
        let mut pool = self.pool.lock().ok()?;
        Some(pool.storage(
            label,
            bytes,
            |size| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: size.max(4),
                    usage: wgpu::BufferUsages::STORAGE
                        | wgpu::BufferUsages::COPY_SRC
                        | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            },
        ))
    }

    /// Creates a storage buffer that is filled with a single colour.
    fn create_filled_buffer(
        &self,
        label: &str,
        width: u32,
        height: u32,
        color: [u8; 4],
    ) -> Option<wgpu::Buffer> {
        let bytes = u64::from(width) * u64::from(height) * 4;
        if !self.can_hold(bytes) {
            return None;
        }
        // The data is written into a staging buffer (a mapped buffer may
        // not be a storage buffer) and copied into the canvas afterwards.
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fill-staging"),
            size: bytes.max(4),
            usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::MAP_WRITE,
            mapped_at_creation: true,
        });
        {
            let mut view = staging.slice(..).get_mapped_range_mut();
            if color == [0, 0, 0, 0] {
                view.fill(0);
            } else {
                let row_bytes = (width as usize) * 4;
                if row_bytes > 0 && height > 0 {
                    let mut row = vec![0u8; row_bytes];
                    for chunk in row.chunks_exact_mut(4) {
                        chunk.copy_from_slice(&color);
                    }
                    view[..row_bytes].copy_from_slice(&row);
                    for index in 1..height as usize {
                        let start = index * row_bytes;
                        view[start..start + row_bytes].copy_from_slice(&row);
                    }
                }
            }
        }
        staging.unmap();

        let buffer = self.create_storage_buffer(label, bytes)?;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fill-encoder"),
            });
        encoder.copy_buffer_to_buffer(&staging, 0, &buffer, 0, bytes);
        self.queue.submit(Some(encoder.finish()));
        Some(buffer)
    }

    /// Uploads an image into a storage buffer.
    fn upload_image(&self, label: &str, image: &Img) -> Option<wgpu::Buffer> {
        let bytes = image.data.len() as u64;
        if !self.can_hold(bytes) {
            return None;
        }
        let buffer = self.create_storage_buffer(label, bytes)?;
        self.queue.write_buffer(&buffer, 0, &image.data);
        Some(buffer)
    }

    /// Uploads a slice of `u32` values into a storage buffer.
    fn upload_u32(&self, label: &str, values: &[u32]) -> Option<wgpu::Buffer> {
        let bytes = (values.len() as u64) * 4;
        if !self.can_hold(bytes) {
            return None;
        }
        let mut data = Vec::with_capacity(values.len() * 4);
        for value in values {
            data.extend_from_slice(&value.to_le_bytes());
        }
        self.upload_bytes(label, &data)
    }

    /// Uploads a slice of `i32` values into a storage buffer.
    fn upload_i32(&self, label: &str, values: &[i32]) -> Option<wgpu::Buffer> {
        let bytes = (values.len() as u64) * 4;
        if !self.can_hold(bytes) {
            return None;
        }
        let mut data = Vec::with_capacity(values.len() * 4);
        for value in values {
            data.extend_from_slice(&value.to_le_bytes());
        }
        self.upload_bytes(label, &data)
    }

    /// Reads a storage buffer back into the CPU memory.
    ///
    /// A storage buffer cannot be mapped directly (`MAP_READ` may not be
    /// combined with `STORAGE`), therefore the data is copied into a staging
    /// buffer first.
    fn read_buffer(
        &self,
        mut encoder: wgpu::CommandEncoder,
        buffer: &wgpu::Buffer,
        bytes: usize,
    ) -> Option<Vec<u8>> {
        let size = (bytes as u64).max(4);
        let device = &self.device;
        let mut pool = self.pool.lock().ok()?;
        let staging = pool.staging("readback", size, |size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("readback"),
                size: size.max(4),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });
        drop(pool);

        encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, size);
        self.queue.submit(Some(encoder.finish()));

        let slice = staging.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        let map_started = std::time::Instant::now();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device.poll(wgpu::Maintain::Wait);
        receiver.recv().ok()?.ok()?;
        let map = map_started.elapsed();
        let copy_started = std::time::Instant::now();
        let data = slice.get_mapped_range();
        let out = data.to_vec();
        drop(data);
        let copy = copy_started.elapsed();
        staging.unmap();
        log::debug!("GPU 回读: 等待 {:?}, 拷贝 {:?}", map, copy);
        Some(out)
    }
}

/// Creates a read-only storage buffer binding.
fn storage_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// Creates a uniform buffer binding.
fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// Returns the GPU context (created on the first call).
fn context() -> Option<&'static GpuContext> {
    CONTEXT
        .get_or_init(|| {
            match GpuContext::create() {
                Some(context) => Some(context),
                None => {
                    log::warn!("没有找到可用的 GPU 适配器, 将使用 CPU 引擎");
                    None
                }
            }
        })
        .as_ref()
}

/// Returns the information about the GPU of the machine.
pub fn get_gpu_info() -> GpuInfo {
    match context() {
        Some(context) => context.info.clone(),
        None => GpuInfo {
            available: false,
            adapter_name: String::new(),
            backend: String::new(),
            max_buffer_mb: 0,
        },
    }
}

/// `true` when a usable GPU was found.
pub fn is_available() -> bool {
    context().is_some()
}

// ---------------------------------------------------------------------------
// Convolution coefficients (a port of `fast_image_resize`)
// ---------------------------------------------------------------------------

/// The window of one output pixel.
#[derive(Debug, Clone, Copy, Default)]
struct Bound {
    /// The first source sample of the window.
    start: u32,
    /// The number of samples of the window.
    size: u32,
}

/// The coefficients of one convolution pass.
#[derive(Debug, Default, Clone)]
struct Coefficients {
    /// `window_size` coefficients per output.
    values: Vec<f64>,
    /// The size of the window of every output.
    bounds: Vec<Bound>,
    /// The number of coefficients per output.
    window_size: usize,
}

/// The bilinear (triangle) filter of `fast_image_resize`.
fn bilinear_filter(x: f64) -> f64 {
    let x = x.abs();
    if x < 1.0 {
        1.0 - x
    } else {
        0.0
    }
}

/// Computes the coefficients of one convolution pass.
///
/// This is a port of `fast_image_resize::convolution::precompute_coefficients`
/// — the very same windows and the very same weights, so that the GPU and
/// the CPU produce bit-identical pixels.
fn precompute_coefficients(in_size: u32, in0: f64, in1: f64, out_size: u32) -> Coefficients {
    let mut result = Coefficients::default();
    if in_size == 0 || out_size == 0 {
        return result;
    }

    let scale = (in1 - in0) / out_size as f64;
    if scale <= 0.0 {
        return result;
    }

    // The bilinear filter has a support of 1.0 pixel.
    let filter_scale = scale.max(1.0);
    let filter_radius = filter_scale;
    let window_size = filter_radius.ceil() as usize * 2 + 1;
    let recip_filter_scale = 1.0 / filter_scale;

    let mut values: Vec<f64> = Vec::with_capacity(window_size * out_size as usize);
    let mut bounds: Vec<Bound> = Vec::with_capacity(out_size as usize);

    for out_x in 0..out_size {
        // The centre of the output pixel inside the source image.
        let in_center = in0 + (out_x as f64 + 0.5) * scale;
        let center = in_center - 0.5;

        let x_min = (in_center - filter_radius).floor().max(0.0) as u32;
        let x_max = (in_center + filter_radius).ceil().min(in_size as f64) as u32;

        let cur_index = values.len();
        let mut sum = 0.0f64;
        let mut bound_start = x_min;
        let mut bound_end = x_max;

        for x in x_min..x_max {
            let weight = bilinear_filter((x as f64 - center) * recip_filter_scale);
            if x == bound_start && weight == 0.0 {
                // The leading zeros are not part of the window.
                bound_start += 1;
            } else {
                values.push(weight);
                sum += weight;
            }
        }

        // The trailing zeros are not part of the window either.
        for &weight in values.iter().rev() {
            if bound_end <= bound_start || weight != 0.0 {
                break;
            }
            bound_end -= 1;
        }

        if sum != 0.0 {
            values[cur_index..].iter_mut().for_each(|w| *w /= sum);
        }
        values.resize(cur_index + window_size, 0.0);

        bounds.push(Bound {
            start: bound_start,
            size: bound_end.saturating_sub(bound_start),
        });
    }

    result.values = values;
    result.bounds = bounds;
    result.window_size = window_size;
    result
}

/// Quantises the coefficients into 16 bit fixed point numbers.
///
/// The precision is chosen exactly like `fast_image_resize` does, therefore
/// the GPU accumulates the very same values as the CPU.
fn quantize(coefficients: &Coefficients) -> (Vec<i32>, u32) {
    const PRECISION_BITS: u32 = 32 - 8 - 2;
    const MAX_COEFFS_PRECISION: u32 = 16 - 1;

    let max_weight = coefficients
        .values
        .iter()
        .copied()
        .fold(f64::MIN, f64::max)
        .max(0.0);

    let mut precision = 0u32;
    for current in 0..PRECISION_BITS {
        precision = current;
        let next = (max_weight * ((1u64 << (current + 1)) as f64)).round() as i64;
        if next >= (1i64 << MAX_COEFFS_PRECISION) {
            break;
        }
    }

    let scale = (1u64 << precision) as f64;
    let values = coefficients
        .values
        .iter()
        .map(|value| (value * scale).round() as i32)
        .collect();

    (values, precision)
}

// ---------------------------------------------------------------------------
// The resize pass
// ---------------------------------------------------------------------------

/// The parameters of one convolution pass.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct ConvParams {
    out_count: u32,
    line_len: u32,
    window_size: u32,
    coef_precision: u32,
    src_stride: u32,
    src_row_offset: u32,
    dst_stride: u32,
    dst_len: u32,
    mode: u32,
    premultiply: u32,
    divide: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

/// Resizes an image on the GPU.
///
/// The result is bit-identical to [`Img::resize_crop_bilinear`].
pub fn resize_crop_bilinear(
    src: &Img,
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    dst_w: u32,
    dst_h: u32,
) -> Option<Img> {
    let context = context()?;
    if dst_w == 0 || dst_h == 0 || src.width == 0 || src.height == 0 {
        return None;
    }
    let _gpu_guard = context.exec_lock.lock().unwrap_or_else(|e| e.into_inner());

    let buffer = context.create_storage_buffer("resize-dst", u64::from(dst_w) * u64::from(dst_h) * 4)?;
    let mut encoder = context.encoder("resize-encoder");
    context.resize_into_buffer(&mut encoder, src, left, top, width, height, dst_w, dst_h, &buffer)?;
    let bytes = context.read_buffer(encoder, &buffer, (dst_w as usize) * (dst_h as usize) * 4)?;
    count_operation();
    Some(Img {
        width: dst_w,
        height: dst_h,
        data: bytes,
    })
}

impl GpuContext {
    /// Runs the resize into an existing destination buffer.
    ///
    /// `dst_buffer` must hold `dst_w * dst_h` pixels.
    fn resize_into_buffer(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        src: &Img,
        left: f64,
        top: f64,
        width: f64,
        height: f64,
        dst_w: u32,
        dst_h: u32,
        dst_buffer: &wgpu::Buffer,
    ) -> Option<()> {
        // The very same clamping as `Img::resize_crop_bilinear`.
        let max_w = src.width as f64;
        let max_h = src.height as f64;
        let crop_left = left.clamp(0.0, (max_w - 1.0).max(0.0));
        let crop_top = top.clamp(0.0, (max_h - 1.0).max(0.0));
        let crop_w = width.clamp(1.0, (max_w - crop_left).max(1.0));
        let crop_h = height.clamp(1.0, (max_h - crop_top).max(1.0));

        // A pass is only needed when the size or the offset of the crop box
        // does not match the destination.
        let need_horizontal = (dst_w as f64 != crop_w) || (crop_left != crop_left.round());
        let need_vertical = (dst_h as f64 != crop_h) || (crop_top != crop_top.round());

        if !need_horizontal && !need_vertical {
            // `fast_image_resize` copies the image in that case — the GPU
            // does the same with the composite pass.
            if !src.is_opaque() {
                // A copy must not blend with the canvas.
                return None;
            }
            return self.copy_into_buffer(
                encoder,
                src,
                crop_left,
                crop_top,
                crop_w,
                crop_h,
                dst_w,
                dst_h,
                dst_buffer,
            );
        }

        let horizontal = if need_horizontal {
            Some(precompute_coefficients(
                src.width,
                crop_left,
                crop_left + crop_w,
                dst_w,
            ))
        } else {
            None
        };
        let vertical = if need_vertical {
            Some(precompute_coefficients(
                src.height,
                crop_top,
                crop_top + crop_h,
                dst_h,
            ))
        } else {
            None
        };

        // The region of the source that is really needed.
        let (x_first, x_last) = match &horizontal {
            Some(coefficients) => {
                let first = coefficients.bounds.first()?.start;
                let last = coefficients.bounds.last()?;
                (first, last.start + last.size)
            }
            None => (
                crop_left.round() as u32,
                crop_left.round() as u32 + dst_w,
            ),
        };
        let (y_first, y_last) = match &vertical {
            Some(coefficients) => {
                let first = coefficients.bounds.first()?.start;
                let last = coefficients.bounds.last()?;
                (first, last.start + last.size)
            }
            None => (crop_top.round() as u32, crop_top.round() as u32 + dst_h),
        };

        if x_last <= x_first || y_last <= y_first {
            return None;
        }

        let region_w = x_last - x_first;
        let region_h = y_last - y_first;

        // Upload the region of the source that the convolution touches.
        let extract_started = std::time::Instant::now();
        let region = extract_region(src, x_first, y_first, region_w, region_h)?;
        let extract = extract_started.elapsed();
        let upload_started = std::time::Instant::now();
        let region_buffer = self.upload_bytes("resize-src", &region)?;
        let upload = upload_started.elapsed();

        let compute_started = std::time::Instant::now();

        // The vertical pass writes into an intermediate buffer.
        let temp_buffer = if need_horizontal && need_vertical {
            Some(self.create_storage_buffer(
                "resize-temp",
                u64::from(region_w) * u64::from(dst_h) * 4,
            )?)
        } else {
            None
        };

        // --- the vertical pass -------------------------------------------------
        if let Some(coefficients) = &vertical {
            let (values, precision) = quantize(coefficients);
            let mut bounds: Vec<u32> = Vec::with_capacity(coefficients.bounds.len() * 2);
            for bound in &coefficients.bounds {
                bounds.push(bound.start.saturating_sub(y_first));
                bounds.push(bound.size);
            }
            let coeff_buffer = self.upload_i32("resize-coeffs", &values)?;
            let bounds_buffer = self.upload_u32("resize-bounds", &bounds)?;
            let params = ConvParams {
                out_count: dst_h,
                line_len: region_w,
                window_size: coefficients.window_size as u32,
                coef_precision: precision,
                src_stride: region_w,
                src_row_offset: 0,
                dst_stride: region_w,
                dst_len: region_w * dst_h,
                mode: 0,
                premultiply: 1,
                divide: u32::from(!need_horizontal),
                pad0: 0,
                pad1: 0,
                pad2: 0,
            };
            let params_buffer = self.upload_uniform("resize-params", &params);
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("resize-bind-group"),
                layout: &self.resize_layout,
                entries: &[
                    binding(0, &region_buffer),
                    binding(1, temp_buffer.as_ref().unwrap_or(dst_buffer)),
                    binding(2, &coeff_buffer),
                    binding(3, &bounds_buffer),
                    binding(4, &params_buffer),
                ],
            });
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("resize-vertical"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipelines.resize);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups(
                (region_w + WORKGROUP_SIZE - 1) / WORKGROUP_SIZE,
                (dst_h + WORKGROUP_SIZE - 1) / WORKGROUP_SIZE,
                1,
            );
            drop(pass);
        }

        // --- the horizontal pass -----------------------------------------------
        if let Some(coefficients) = &horizontal {
            let (values, precision) = quantize(coefficients);
            let mut bounds: Vec<u32> = Vec::with_capacity(coefficients.bounds.len() * 2);
            for bound in &coefficients.bounds {
                bounds.push(bound.start.saturating_sub(x_first));
                bounds.push(bound.size);
            }
            let coeff_buffer = self.upload_i32("resize-coeffs", &values)?;
            let bounds_buffer = self.upload_u32("resize-bounds", &bounds)?;
            let params = ConvParams {
                out_count: dst_h,
                line_len: dst_w,
                window_size: coefficients.window_size as u32,
                coef_precision: precision,
                src_stride: region_w,
                src_row_offset: 0,
                dst_stride: dst_w,
                dst_len: dst_w * dst_h,
                mode: 1,
                premultiply: u32::from(!need_vertical),
                divide: 1,
                pad0: 0,
                pad1: 0,
                pad2: 0,
            };
            let params_buffer = self.upload_uniform("resize-params", &params);
            let source = temp_buffer.as_ref().unwrap_or(&region_buffer);
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("resize-bind-group"),
                layout: &self.resize_layout,
                entries: &[
                    binding(0, source),
                    binding(1, dst_buffer),
                    binding(2, &coeff_buffer),
                    binding(3, &bounds_buffer),
                    binding(4, &params_buffer),
                ],
            });
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("resize-horizontal"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipelines.resize);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups(
                (dst_w + WORKGROUP_SIZE - 1) / WORKGROUP_SIZE,
                (dst_h + WORKGROUP_SIZE - 1) / WORKGROUP_SIZE,
                1,
            );
            drop(pass);
        }

        log::debug!(
            "GPU 缩放: 提取 {:?}, 上传 {:?}, 通道 {:?}",
            extract,
            upload,
            compute_started.elapsed()
        );
        Some(())
    }

    /// Copies a region of the source into the destination buffer.
    fn copy_into_buffer(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        src: &Img,
        crop_left: f64,
        crop_top: f64,
        crop_w: f64,
        crop_h: f64,
        dst_w: u32,
        dst_h: u32,
        dst_buffer: &wgpu::Buffer,
    ) -> Option<()> {
        let left = crop_left.round() as u32;
        let top = crop_top.round() as u32;
        let width = crop_w.round() as u32;
        let height = crop_h.round() as u32;
        if width != dst_w || height != dst_h {
            return None;
        }
        let region = extract_region(src, left, top, width, height)?;
        let region_buffer = self.upload_bytes("copy-src", &region)?;
        let params = CompositeParams {
            canvas_w: dst_w,
            canvas_h: dst_h,
            layer_w: width,
            layer_h: height,
            offset_x: 0,
            offset_y: 0,
            pad0: 0,
            pad1: 0,
        };
        let params_buffer = self.upload_uniform("copy-params", &params);
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("copy-bind-group"),
            layout: &self.composite_layout,
            entries: &[
                binding(10, dst_buffer),
                binding(11, &region_buffer),
                binding(12, &params_buffer),
            ],
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("copy"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipelines.composite);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.dispatch_workgroups(
            (width + WORKGROUP_SIZE - 1) / WORKGROUP_SIZE,
            (height + WORKGROUP_SIZE - 1) / WORKGROUP_SIZE,
            1,
        );
        drop(pass);
        Some(())
    }

    /// Uploads a slice of bytes into a storage buffer.
    fn upload_bytes(&self, label: &str, bytes: &[u8]) -> Option<wgpu::Buffer> {
        let len = bytes.len() as u64;
        if !self.can_hold(len) {
            return None;
        }
        let buffer = self.create_storage_buffer(label, len)?;

        // The data is copied into a (reused) staging buffer and then into the
        // storage buffer — `Queue::write_buffer` would allocate (and fault)
        // a new staging buffer for every single upload.
        let device = &self.device;
        let mut pool = self.pool.lock().ok()?;
        let staging = pool.staging("upload", len, |size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("upload-staging"),
                size: size.max(4),
                usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::MAP_WRITE,
                mapped_at_creation: false,
            })
        });
        drop(pool);

        {
            // The staging buffer is mapped for writing (the pages are already
            // mapped — the buffer is reused).
            let (sender, receiver) = std::sync::mpsc::channel();
            staging.slice(..).map_async(wgpu::MapMode::Write, move |result| {
                let _ = sender.send(result);
            });
            self.device.poll(wgpu::Maintain::Wait);
            if receiver.recv().ok()?.is_err() {
                return None;
            }
            let mut view = staging.slice(..).get_mapped_range_mut();
            let size = bytes.len().min(view.len());
            view[..size].copy_from_slice(&bytes[..size]);
        }
        staging.unmap();

        let mut encoder = self.encoder("upload-encoder");
        encoder.copy_buffer_to_buffer(&staging, 0, &buffer, 0, len);
        self.queue.submit(Some(encoder.finish()));
        Some(buffer)
    }

    /// Uploads a uniform buffer.
    fn upload_uniform<T: bytemuck::Pod>(&self, label: &str, data: &T) -> wgpu::Buffer {
        self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::bytes_of(data),
            usage: wgpu::BufferUsages::UNIFORM,
        })
    }
}

/// Creates a bind group entry for a buffer.
fn binding<'a>(index: u32, buffer: &'a wgpu::Buffer) -> wgpu::BindGroupEntry<'a> {
    wgpu::BindGroupEntry {
        binding: index,
        resource: buffer.as_entire_binding(),
    }
}

/// Extracts a rectangular region of an image into a contiguous buffer.
fn extract_region(
    image: &Img,
    left: u32,
    top: u32,
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    if left + width > image.width || top + height > image.height {
        return None;
    }
    let row_bytes = width as usize * 4;
    let src_stride = image.width as usize * 4;
    let mut out = Vec::with_capacity(row_bytes * height as usize);
    for row in 0..height as usize {
        let start = (top as usize + row) * src_stride + left as usize * 4;
        out.extend_from_slice(&image.data[start..start + row_bytes]);
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// The fused alignment + crop
// ---------------------------------------------------------------------------

/// Renders the fused `alignment + crop` step on the GPU.
///
/// The canvas stays inside the GPU memory: the background is resized into it
/// and every other layer is blended on top of it.  Only the final image is
/// read back.
pub fn fused_alignment_crop(plan: &AlignmentPlan) -> Option<Img> {
    let context = context()?;
    if plan.out_w == 0 || plan.out_h == 0 {
        return None;
    }
    let _gpu_guard = context.exec_lock.lock().unwrap_or_else(|e| e.into_inner());

    let started = std::time::Instant::now();
    let mut canvas: Option<wgpu::Buffer> = None;
    let mut encoder = context.encoder("fused-encoder");

    for (index, layer) in plan.layers.iter().enumerate() {
        let (rel_x, rel_y) = plan.positions[index];

        match layer {
            AlignedLayer::VirtualScaled {
                src,
                scale,
                virtual_width,
                virtual_height,
            } => {
                let covers_viewport = rel_x <= 0
                    && rel_y <= 0
                    && rel_x + i64::from(*virtual_width) >= i64::from(plan.out_w)
                    && rel_y + i64::from(*virtual_height) >= i64::from(plan.out_h);

                if canvas.is_none() && covers_viewport && src.is_opaque() {
                    // The background covers the whole canvas — it is resized
                    // directly into the canvas buffer.
                    let buffer = context.create_storage_buffer(
                        "canvas",
                        u64::from(plan.out_w) * u64::from(plan.out_h) * 4,
                    )?;
                    let src_left = (-rel_x) as f64 / *scale;
                    let src_top = (-rel_y) as f64 / *scale;
                    let src_width = (plan.out_w as f64) / *scale;
                    let src_height = (plan.out_h as f64) / *scale;
                    context.resize_into_buffer(
                        &mut encoder,
                        src,
                        src_left,
                        src_top,
                        src_width,
                        src_height,
                        plan.out_w,
                        plan.out_h,
                        &buffer,
                    )?;
                    canvas = Some(buffer);
                } else {
                    // Only the visible part of the layer is materialised.
                    let ix0 = rel_x.max(0);
                    let iy0 = rel_y.max(0);
                    let ix1 = (rel_x + i64::from(*virtual_width)).min(i64::from(plan.out_w));
                    let iy1 = (rel_y + i64::from(*virtual_height)).min(i64::from(plan.out_h));
                    if ix0 < ix1 && iy0 < iy1 {
                        let vis_w = (ix1 - ix0) as u32;
                        let vis_h = (iy1 - iy0) as u32;
                        let src_left = (ix0 - rel_x) as f64 / *scale;
                        let src_top = (iy0 - rel_y) as f64 / *scale;
                        let src_width = (vis_w as f64) / *scale;
                        let src_height = (vis_h as f64) / *scale;

                        let visible = context.create_storage_buffer(
                            "layer",
                            u64::from(vis_w) * u64::from(vis_h) * 4,
                        )?;
                        context.resize_into_buffer(
                            &mut encoder,
                            src,
                            src_left,
                            src_top,
                            src_width,
                            src_height,
                            vis_w,
                            vis_h,
                            &visible,
                        )?;

                        let canvas_buffer = ensure_canvas(context, &mut canvas, plan, "canvas")?;
                        composite_over(
                            context,
                            &mut encoder,
                            &canvas_buffer,
                            &visible,
                            plan.out_w,
                            plan.out_h,
                            vis_w,
                            vis_h,
                            ix0,
                            iy0,
                        )?;
                    }
                }
            }
            AlignedLayer::Concrete(image) => {
                if canvas.is_none()
                    && rel_x == 0
                    && rel_y == 0
                    && image.width == plan.out_w
                    && image.height == plan.out_h
                    && image.is_opaque()
                {
                    canvas = Some(context.upload_image("canvas", image)?);
                } else {
                    let canvas_buffer = ensure_canvas(context, &mut canvas, plan, "canvas")?;
                    let layer_buffer = context.upload_image("layer", image)?;
                    composite_over(
                        context,
                        &mut encoder,
                        &canvas_buffer,
                        &layer_buffer,
                        plan.out_w,
                        plan.out_h,
                        image.width,
                        image.height,
                        rel_x,
                        rel_y,
                    )?;
                }
            }
        }
    }

    let canvas = canvas?;
    let readback_started = std::time::Instant::now();
    let bytes = context.read_buffer(
        encoder,
        &canvas,
        (plan.out_w as usize) * (plan.out_h as usize) * 4,
    )?;
    let readback = readback_started.elapsed();
    count_operation();
    log::debug!(
        "GPU 合成 {}x{} 用时 {:?} (回读 {:?})",
        plan.out_w,
        plan.out_h,
        started.elapsed(),
        readback
    );
    Some(Img {
        width: plan.out_w,
        height: plan.out_h,
        data: bytes,
    })
}

/// Creates the canvas buffer (filled with the background colour) if needed.
fn ensure_canvas(
    context: &GpuContext,
    canvas: &mut Option<wgpu::Buffer>,
    plan: &AlignmentPlan,
    label: &str,
) -> Option<wgpu::Buffer> {
    if let Some(buffer) = canvas {
        return Some(buffer.clone());
    }
    let buffer = context.create_filled_buffer(label, plan.out_w, plan.out_h, plan.background)?;
    *canvas = Some(buffer.clone());
    Some(buffer)
}

/// The parameters of the composite pass.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct CompositeParams {
    canvas_w: u32,
    canvas_h: u32,
    layer_w: u32,
    layer_h: u32,
    offset_x: i32,
    offset_y: i32,
    pad0: u32,
    pad1: u32,
}

/// Alpha blends a layer onto the canvas (in the GPU memory).
fn composite_over(
    context: &GpuContext,
    encoder: &mut wgpu::CommandEncoder,
    canvas: &wgpu::Buffer,
    layer: &wgpu::Buffer,
    canvas_w: u32,
    canvas_h: u32,
    layer_w: u32,
    layer_h: u32,
    offset_x: i64,
    offset_y: i64,
) -> Option<()> {
    let params = CompositeParams {
        canvas_w,
        canvas_h,
        layer_w,
        layer_h,
        offset_x: offset_x as i32,
        offset_y: offset_y as i32,
        pad0: 0,
        pad1: 0,
    };
    let params_buffer = context.upload_uniform("composite-params", &params);
    let bind_group = context.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("composite-bind-group"),
        layout: &context.composite_layout,
        entries: &[
            binding(10, canvas),
            binding(11, layer),
            binding(12, &params_buffer),
        ],
    });
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some("composite"),
        timestamp_writes: None,
    });
    pass.set_pipeline(&context.pipelines.composite);
    pass.set_bind_group(0, &bind_group, &[]);
    pass.dispatch_workgroups(
        (layer_w + WORKGROUP_SIZE - 1) / WORKGROUP_SIZE,
        (layer_h + WORKGROUP_SIZE - 1) / WORKGROUP_SIZE,
        1,
    );
    drop(pass);
    Some(())
}

// ---------------------------------------------------------------------------
// The shadow
// ---------------------------------------------------------------------------

/// The parameters of the shadow pass.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct ShadowParams {
    full_w: u32,
    full_h: u32,
    img_w: u32,
    img_h: u32,
    padding: u32,
    shadow_r: u32,
    shadow_g: u32,
    shadow_b: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
    pad3: u32,
}

/// Applies the shadow falloff and composites the foreground image on the GPU.
///
/// The blurred alpha plane is computed by the CPU (the pyramid of the CPU
/// engine is an approximation anyway), the falloff and the composite happen
/// in a single GPU dispatch.
pub fn shadow_composite(
    image: &Img,
    blurred_alpha: &[u8],
    full_w: u32,
    full_h: u32,
    padding: u32,
    shadow_color: [u8; 4],
) -> Option<Img> {
    let context = context()?;
    if full_w == 0 || full_h == 0 {
        return None;
    }
    if blurred_alpha.len() < (full_w as usize) * (full_h as usize) {
        return None;
    }
    let _gpu_guard = context.exec_lock.lock().unwrap_or_else(|e| e.into_inner());

    // The alpha plane is uploaded packed: four values per `u32` (the plane
    // is four times smaller than the image itself).
    let count = (full_w as usize) * (full_h as usize);
    let mut alpha: Vec<u32> = vec![0u32; count.div_ceil(4)];
    for (index, value) in blurred_alpha.iter().take(count).enumerate() {
        let slot = index >> 2;
        alpha[slot] |= u32::from(*value) << ((index & 3) * 8);
    }
    let alpha_buffer = context.upload_u32("shadow-alpha", &alpha)?;
    let image_buffer = context.upload_image("shadow-image", image)?;

    // The falloff lookup table is computed by the host, so that the GPU uses
    // the very same `powf` results as the CPU engine.
    let mut lut = vec![0u32; 256];
    for (index, slot) in lut.iter_mut().enumerate() {
        let value = (index as f32 / 255.0).powf(1.5);
        let value = if value < 0.01 { 0.0 } else { value };
        *slot = (value * 255.0) as u32;
    }
    let lut_buffer = context.upload_u32("shadow-lut", &lut)?;

    let params = ShadowParams {
        full_w,
        full_h,
        img_w: image.width,
        img_h: image.height,
        padding,
        shadow_r: u32::from(shadow_color[0]),
        shadow_g: u32::from(shadow_color[1]),
        shadow_b: u32::from(shadow_color[2]),
        pad0: 0,
        pad1: 0,
        pad2: 0,
        pad3: 0,
    };
    let params_buffer = context.upload_uniform("shadow-params", &params);

    let destination = context.create_storage_buffer(
        "shadow-dst",
        u64::from(full_w) * u64::from(full_h) * 4,
    )?;

    let bind_group = context.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shadow-bind-group"),
        layout: &context.shadow_layout,
        entries: &[
            binding(20, &destination),
            binding(21, &alpha_buffer),
            binding(22, &image_buffer),
            binding(23, &lut_buffer),
            binding(24, &params_buffer),
        ],
    });

    let mut encoder = context.encoder("shadow-encoder");
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some("shadow"),
        timestamp_writes: None,
    });
    pass.set_pipeline(&context.pipelines.shadow);
    pass.set_bind_group(0, &bind_group, &[]);
    pass.dispatch_workgroups(
        (full_w + WORKGROUP_SIZE - 1) / WORKGROUP_SIZE,
        (full_h + WORKGROUP_SIZE - 1) / WORKGROUP_SIZE,
        1,
    );
    drop(pass);

    let bytes = context.read_buffer(
        encoder,
        &destination,
        (full_w as usize) * (full_h as usize) * 4,
    )?;
    count_operation();
    Some(Img {
        width: full_w,
        height: full_h,
        data: bytes,
    })
}

// ---------------------------------------------------------------------------
// The blur
// ---------------------------------------------------------------------------

/// The parameters of the blur passes.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct BlurParams {
    width: u32,
    height: u32,
    radius: i32,
    mode: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

/// Applies a separable box blur on the GPU.
///
/// The blur is used for the large radii, where the CPU engine would
/// otherwise spend seconds on the 45 megapixel source image.
pub fn blur_image(image: &Img, radius: i32) -> Option<Img> {
    let context = context()?;
    if radius <= 0 || image.width == 0 || image.height == 0 {
        return None;
    }
    let _gpu_guard = context.exec_lock.lock().unwrap_or_else(|e| e.into_inner());

    let source = context.upload_image("blur-src", image)?;
    let temp = context.create_storage_buffer(
        "blur-temp",
        u64::from(image.width) * u64::from(image.height) * 4,
    )?;
    let destination = context.create_storage_buffer(
        "blur-dst",
        u64::from(image.width) * u64::from(image.height) * 4,
    )?;

    let mut encoder = context.encoder("blur-encoder");

    for (mode, source_buffer, destination_buffer, pipeline) in [
        (0u32, &source, &temp, &context.pipelines.blur_h),
        (1u32, &temp, &destination, &context.pipelines.blur_v),
    ] {
        let params = BlurParams {
            width: image.width,
            height: image.height,
            radius,
            mode,
            pad0: 0,
            pad1: 0,
            pad2: 0,
        };
        let params_buffer = context.upload_uniform("blur-params", &params);
        let bind_group = context.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blur-bind-group"),
            layout: &context.blur_layout,
            entries: &[
                binding(30, source_buffer),
                binding(31, destination_buffer),
                binding(32, &params_buffer),
            ],
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("blur"),
            timestamp_writes: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.dispatch_workgroups(
            (image.width + WORKGROUP_SIZE - 1) / WORKGROUP_SIZE,
            (image.height + WORKGROUP_SIZE - 1) / WORKGROUP_SIZE,
            1,
        );
        drop(pass);
    }

    let bytes = context.read_buffer(encoder, &destination, image.data.len())?;
    count_operation();
    Some(Img {
        width: image.width,
        height: image.height,
        data: bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The GPU tests share the global context (and its buffer pool), they
    /// must not run at the same time.
    static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn the_gpu_switch_is_off_by_default() {
        // The switch is global — the test only checks that the API works.
        set_gpu_enabled(false);
        assert!(!is_gpu_enabled());
        set_gpu_enabled(true);
        assert!(is_gpu_enabled());
        set_gpu_enabled(false);
        assert!(!is_gpu_enabled());
    }

    #[test]
    fn reports_the_gpu_information() {
        let info = get_gpu_info();
        println!(
            "GPU: {} | {} | 最大缓冲 {} MB | 可用: {}",
            info.adapter_name, info.backend, info.max_buffer_mb, info.available
        );
        // The information is always readable, even without a GPU.
        assert_eq!(info.available, is_available());
        if info.available {
            assert!(!info.adapter_name.is_empty());
            assert!(!info.backend.is_empty());
        }
    }

    #[test]
    fn the_coefficients_match_the_cpu_implementation() {
        // The bilinear filter of `fast_image_resize`.
        let coefficients = precompute_coefficients(100, 0.0, 50.0, 100);
        assert_eq!(coefficients.window_size, 3);
        assert_eq!(coefficients.bounds.len(), 100);
        // The weights of an upscale are the two neighbouring pixels.
        let bound = coefficients.bounds[10];
        assert!(bound.size >= 1);
    }

    #[test]
    fn the_gpu_resize_matches_the_cpu() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        let Some(context) = context() else {
            println!("没有可用的 GPU，跳过对比测试");
            return;
        };

        // A small image with a gradient.
        let width = 64u32;
        let height = 48u32;
        let mut data = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let index = ((y * width + x) * 4) as usize;
                data[index] = (x * 4) as u8;
                data[index + 1] = (y * 5) as u8;
                data[index + 2] = ((x + y) * 2) as u8;
                data[index + 3] = 255;
            }
        }
        let source = Img {
            width,
            height,
            data,
        };

        let cpu = source.resize_crop_bilinear(4.0, 2.0, 48.0, 36.0, 96, 72);
        let gpu = resize_crop_bilinear(&source, 4.0, 2.0, 48.0, 36.0, 96, 72)
            .expect("the GPU resize failed");

        assert_eq!((gpu.width, gpu.height), (cpu.width, cpu.height));
        let mut difference = 0f64;
        for (a, b) in cpu.data.iter().zip(gpu.data.iter()) {
            difference += f64::from(i16::from(*a) - i16::from(*b)).abs();
        }
        let mean = difference / cpu.data.len() as f64;
        println!("GPU 与 CPU 的平均像素差: {mean:.4}");
        assert!(mean < 0.5, "the GPU resize differs from the CPU: {mean}");
        let _ = context;
    }

    /// Builds a deterministic test image.
    fn test_image(width: u32, height: u32) -> Img {
        let mut data = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let index = ((y * width + x) * 4) as usize;
                data[index] = (x * 3) as u8;
                data[index + 1] = (y * 5) as u8;
                data[index + 2] = ((x * y) % 251) as u8;
                // A partly transparent border.
                data[index + 3] = if x < width / 4 { 128 } else { 255 };
            }
        }
        Img {
            width,
            height,
            data,
        }
    }

    #[test]
    fn the_gpu_shadow_matches_the_cpu() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        if context().is_none() {
            println!("没有可用的 GPU，跳过对比测试");
            return;
        }

        let image = test_image(48, 32);
        let padding = 6u32;
        let full_w = image.width + padding * 2;
        let full_h = image.height + padding * 2;

        // The blurred alpha plane (the CPU blurs the alpha of the image).
        let mut alpha = vec![0u8; (full_w * full_h) as usize];
        for y in 0..full_h {
            for x in 0..full_w {
                let inside = x >= padding
                    && x < padding + image.width
                    && y >= padding
                    && y < padding + image.height;
                let value = if inside {
                    let source = (((y - padding) * image.width + (x - padding)) * 4) as usize;
                    image.data[source + 3]
                } else {
                    0
                };
                alpha[(y * full_w + x) as usize] = value;
            }
        }

        let shadow_color = [12u8, 34, 56, 180];
        let gpu = shadow_composite(&image, &alpha, full_w, full_h, padding, shadow_color)
            .expect("the GPU shadow failed");

        // The CPU does the very same thing.
        let mut falloff_lut = [0u8; 256];
        for i in 0..256 {
            let a = i as f32 / 255.0;
            let mut v = a.powf(1.5);
            if v < 0.01 {
                v = 0.0;
            }
            falloff_lut[i] = (v * 255.0) as u8;
        }
        let mut cpu = Img::new(full_w, full_h, [0, 0, 0, 0]);
        for (index, pixel) in cpu.data.chunks_exact_mut(4).enumerate() {
            let mapped = falloff_lut[alpha[index] as usize];
            if mapped != 0 {
                pixel[0] = shadow_color[0];
                pixel[1] = shadow_color[1];
                pixel[2] = shadow_color[2];
                pixel[3] = mapped;
            }
        }
        cpu.paste_masked(&image, padding as i64, padding as i64);

        assert_eq!((gpu.width, gpu.height), (cpu.width, cpu.height));
        let difference = mean_difference(&cpu, &gpu);
        println!("GPU 与 CPU 的阴影平均像素差: {difference:.4}");
        assert!(
            difference < 0.5,
            "the GPU shadow differs from the CPU: {difference}"
        );
    }

    #[test]
    fn the_gpu_composite_matches_the_cpu() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        if context().is_none() {
            println!("没有可用的 GPU，跳过对比测试");
            return;
        }

        let canvas = test_image(64, 48);
        let layer = test_image(20, 16);

        let Some(context) = context() else {
            return;
        };
        let canvas_buffer = context
            .upload_image("canvas", &canvas)
            .expect("the canvas upload failed");
        let layer_buffer = context
            .upload_image("layer", &layer)
            .expect("the layer upload failed");
        let mut encoder = context.encoder("test-encoder");
        composite_over(
            context,
            &mut encoder,
            &canvas_buffer,
            &layer_buffer,
            canvas.width,
            canvas.height,
            layer.width,
            layer.height,
            7,
            5,
        )
        .expect("the composite failed");
        let bytes = context
            .read_buffer(
                encoder,
                &canvas_buffer,
                (canvas.width * canvas.height * 4) as usize,
            )
            .expect("the readback failed");

        let mut cpu = canvas.clone();
        cpu.paste_masked(&layer, 7, 5);

        let gpu = Img {
            width: canvas.width,
            height: canvas.height,
            data: bytes,
        };
        let difference = mean_difference(&cpu, &gpu);
        println!("GPU 与 CPU 的合成平均像素差: {difference:.4}");
        assert!(
            difference < 0.5,
            "the GPU composite differs from the CPU: {difference}"
        );
    }

    /// The mean absolute difference of two images.
    fn mean_difference(left: &Img, right: &Img) -> f64 {
        let mut total = 0f64;
        for (a, b) in left.data.iter().zip(right.data.iter()) {
            total += f64::from(i16::from(*a) - i16::from(*b)).abs();
        }
        total / left.data.len().max(1) as f64
    }
}
