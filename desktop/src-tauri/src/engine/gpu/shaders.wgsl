// The WGSL compute shaders of the GPU backend.
//
// Every image is stored as a packed RGBA8 `array<u32>` storage buffer (one
// `u32` per pixel, `r | g << 8 | b << 16 | a << 24`).  Storage buffers are
// used instead of 2D textures on purpose: the WebGPU / Metal limit for the
// size of a 2D texture is 8192 pixels, while a 92 megapixel render
// (`11145 x 8321`) does not fit into a single texture.  A storage buffer has
// no such limit (only `max_storage_buffer_binding_size`, which is 1 GB on
// Metal and 2 GB on DX12 / Vulkan).
//
// Every entry point uses its own range of binding numbers, because all the
// module scope variables of a WGSL module share the same namespace.

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Unpacks a packed RGBA8 pixel.
fn unpack_rgba(value: u32) -> vec4<u32> {
    return vec4<u32>(
        value & 0xffu,
        (value >> 8u) & 0xffu,
        (value >> 16u) & 0xffu,
        (value >> 24u) & 0xffu,
    );
}

/// Packs a RGBA8 pixel.
fn pack_rgba(color: vec4<u32>) -> u32 {
    return (color.x & 0xffu)
        | ((color.y & 0xffu) << 8u)
        | ((color.z & 0xffu) << 16u)
        | ((color.w & 0xffu) << 24u);
}

/// `round(a * b / 255)` — the helper `fast_image_resize` uses to
/// premultiply the colour channels with the alpha channel.
fn mul_div_255(a: u32, b: u32) -> u32 {
    let tmp = a * b + 128u;
    return ((tmp >> 8u) + tmp) >> 8u;
}

/// `round(v / 255)` — the helper the CPU engine uses for the alpha blend of
/// `Img::paste_masked`.
fn div_255(value: u32) -> u32 {
    return (value + 1u + (value >> 8u)) >> 8u;
}

/// `round(255 * 2^9 / alpha)` — the reciprocal table `fast_image_resize` uses
/// to divide the colour channels by the alpha channel again.
fn recip_alpha(alpha: u32) -> u32 {
    if (alpha == 0u) {
        return 0u;
    }
    return ((255u * 512u) / alpha + 1u) >> 1u;
}

/// Divides a colour channel by the alpha channel again.
fn div_and_clip(value: u32, reciprocal: u32) -> u32 {
    return min((value * reciprocal + 128u) >> 8u, 255u);
}

// ---------------------------------------------------------------------------
// Resize (crop + bilinear convolution) — bindings 0 .. 4
// ---------------------------------------------------------------------------

/// The parameters of one convolution pass.
struct ConvParams {
    /// Number of output lines (rows).
    out_count: u32,
    /// Number of pixels per output line.
    line_len: u32,
    /// Number of coefficients per output.
    window_size: u32,
    /// The fixed point precision of the coefficients (in bits).
    coef_precision: u32,
    /// The stride of a source line (in pixels).
    src_stride: u32,
    /// The row offset of the source (only used by the horizontal pass).
    src_row_offset: u32,
    /// The stride of a destination line (in pixels).
    dst_stride: u32,
    /// The total number of destination pixels.
    dst_len: u32,
    /// `0` = vertical pass, `1` = horizontal pass.
    mode: u32,
    /// `1` = premultiply the source pixels with their alpha channel.
    premultiply: u32,
    /// `1` = divide the result by its alpha channel again.
    divide: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

@group(0) @binding(0) var<storage, read> src: array<u32>;
@group(0) @binding(1) var<storage, read_write> dst: array<u32>;
@group(0) @binding(2) var<storage, read> coeffs: array<i32>;
@group(0) @binding(3) var<storage, read> bounds: array<vec2<u32>>;
@group(0) @binding(4) var<uniform> params: ConvParams;

/// One separable convolution pass (vertical or horizontal).
///
/// The arithmetic is a bit-exact port of `fast_image_resize`: the
/// coefficients are 16 bit fixed point numbers, the accumulation happens in
/// `i32` and the result is rounded with `(sum + 2^(precision-1)) >> precision`.
/// The GPU therefore produces the very same pixels as the CPU engine.
@compute @workgroup_size(16, 16)
fn resize_pass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let oy = gid.y;
    if (ox >= params.line_len || oy >= params.out_count) {
        return;
    }

    // The coefficient index belongs to the output line for the vertical pass
    // and to the output column for the horizontal pass.
    var coeff_index = oy;
    var src_base = ox;
    var src_step = params.src_stride;
    if (params.mode == 1u) {
        coeff_index = ox;
        src_base = (oy + params.src_row_offset) * params.src_stride;
        src_step = 1u;
    }

    let bound = bounds[coeff_index];
    let coeff_base = coeff_index * params.window_size;
    let initial = 1i << (params.coef_precision - 1u);

    var accumulator = vec4<i32>(initial);
    for (var k: u32 = 0u; k < bound.y; k = k + 1u) {
        let weight = coeffs[coeff_base + k];
        var pixel = unpack_rgba(src[src_base + (bound.x + k) * src_step]);
        if (params.premultiply == 1u) {
            pixel = vec4<u32>(
                mul_div_255(pixel.x, pixel.w),
                mul_div_255(pixel.y, pixel.w),
                mul_div_255(pixel.z, pixel.w),
                pixel.w,
            );
        }
        accumulator = accumulator + vec4<i32>(pixel) * weight;
    }

    var result = clamp(
        accumulator >> vec4<u32>(params.coef_precision),
        vec4<i32>(0),
        vec4<i32>(255),
    );

    if (params.divide == 1u) {
        let alpha = u32(result.w);
        let reciprocal = recip_alpha(alpha);
        result = vec4<i32>(
            i32(div_and_clip(u32(result.x), reciprocal)),
            i32(div_and_clip(u32(result.y), reciprocal)),
            i32(div_and_clip(u32(result.z), reciprocal)),
            i32(alpha),
        );
    }

    dst[oy * params.dst_stride + ox] = pack_rgba(vec4<u32>(result));
}

// ---------------------------------------------------------------------------
// Compositing — bindings 10 .. 12
// ---------------------------------------------------------------------------

/// The parameters of the composite pass.
struct CompositeParams {
    canvas_w: u32,
    canvas_h: u32,
    layer_w: u32,
    layer_h: u32,
    offset_x: i32,
    offset_y: i32,
    _pad0: u32,
    _pad1: u32,
};

@group(0) @binding(10) var<storage, read_write> canvas: array<u32>;
@group(0) @binding(11) var<storage, read> layer: array<u32>;
@group(0) @binding(12) var<uniform> composite: CompositeParams;

/// Alpha blends a layer onto the canvas — in place, inside the GPU memory.
///
/// The blend is a bit-exact port of `Img::paste_masked`:
/// `dst = (src * m + dst * (255 - m)) / 255` for the colour channels and
/// `dst.a = (m * m + dst.a * (255 - m)) / 255` for the alpha channel.
@compute @workgroup_size(16, 16)
fn composite_over(@builtin(global_invocation_id) gid: vec3<u32>) {
    let lx = gid.x;
    let ly = gid.y;
    if (lx >= composite.layer_w || ly >= composite.layer_h) {
        return;
    }

    let cx = i32(lx) + composite.offset_x;
    let cy = i32(ly) + composite.offset_y;
    if (cx < 0 || cy < 0 || cx >= i32(composite.canvas_w) || cy >= i32(composite.canvas_h)) {
        return;
    }

    let source = unpack_rgba(layer[ly * composite.layer_w + lx]);
    let mask = source.w;
    if (mask == 0u) {
        return;
    }

    let index = u32(cy) * composite.canvas_w + u32(cx);
    if (mask == 255u) {
        canvas[index] = pack_rgba(source);
        return;
    }

    let backdrop = unpack_rgba(canvas[index]);
    let inverse = 255u - mask;
    canvas[index] = pack_rgba(vec4<u32>(
        div_255(source.x * mask + backdrop.x * inverse),
        div_255(source.y * mask + backdrop.y * inverse),
        div_255(source.z * mask + backdrop.z * inverse),
        div_255(mask * mask + backdrop.w * inverse),
    ));
}

// ---------------------------------------------------------------------------
// Shadow — bindings 20 .. 24
// ---------------------------------------------------------------------------

/// The parameters of the shadow pass.
struct ShadowParams {
    full_w: u32,
    full_h: u32,
    img_w: u32,
    img_h: u32,
    padding: u32,
    shadow_r: u32,
    shadow_g: u32,
    shadow_b: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
    _pad3: u32,
};

@group(0) @binding(20) var<storage, read_write> shadow_dst: array<u32>;
@group(0) @binding(21) var<storage, read> alpha_plane: array<u32>;
@group(0) @binding(22) var<storage, read> foreground: array<u32>;
@group(0) @binding(23) var<storage, read> falloff_lut: array<u32>;
@group(0) @binding(24) var<uniform> shadow: ShadowParams;

/// Applies the `pow(a, 1.5)` shadow falloff and composites the foreground
/// image — in a single dispatch.
///
/// The falloff lookup table is uploaded by the host so that the GPU uses the
/// very same `powf` results as the CPU engine.
@compute @workgroup_size(16, 16)
fn shadow_apply_and_composite(@builtin(global_invocation_id) gid: vec3<u32>) {
    let x = gid.x;
    let y = gid.y;
    if (x >= shadow.full_w || y >= shadow.full_h) {
        return;
    }

    // The alpha plane is packed: four values per `u32`.
    let index = y * shadow.full_w + x;
    let packed = alpha_plane[index >> 2u];
    let alpha = (packed >> ((index & 3u) * 8u)) & 0xffu;
    let mapped = falloff_lut[alpha];

    var result = vec4<u32>(0u);
    if (mapped != 0u) {
        result = vec4<u32>(shadow.shadow_r, shadow.shadow_g, shadow.shadow_b, mapped);
    }

    let fx = i32(x) - i32(shadow.padding);
    let fy = i32(y) - i32(shadow.padding);
    if (fx >= 0 && fy >= 0 && fx < i32(shadow.img_w) && fy < i32(shadow.img_h)) {
        let source = unpack_rgba(foreground[u32(fy) * shadow.img_w + u32(fx)]);
        let mask = source.w;
        if (mask != 0u) {
            if (mask == 255u) {
                result = source;
            } else {
                let inverse = 255u - mask;
                result = vec4<u32>(
                    div_255(source.x * mask + result.x * inverse),
                    div_255(source.y * mask + result.y * inverse),
                    div_255(source.z * mask + result.z * inverse),
                    div_255(mask * mask + result.w * inverse),
                );
            }
        }
    }

    shadow_dst[y * shadow.full_w + x] = pack_rgba(result);
}

// ---------------------------------------------------------------------------
// Separable box blur — bindings 30 .. 32
// ---------------------------------------------------------------------------

/// The parameters of the blur passes.
struct BlurParams {
    width: u32,
    height: u32,
    radius: i32,
    /// `0` = horizontal pass, `1` = vertical pass.
    mode: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

@group(0) @binding(30) var<storage, read> blur_src: array<u32>;
@group(0) @binding(31) var<storage, read_write> blur_dst: array<u32>;
@group(0) @binding(32) var<uniform> blur: BlurParams;

/// One horizontal box blur pass.
///
/// The kernel uses the very same fixed point arithmetic as Pillow
/// (`(1 << 24) / (2 * radius + 1)`), therefore the result is very close to
/// the CPU implementation (the CPU uses a multi scale pyramid for large
/// radii, which is an approximation of the exact blur anyway).
@compute @workgroup_size(16, 16)
fn blur_h(@builtin(global_invocation_id) gid: vec3<u32>) {
    let x = gid.x;
    let y = gid.y;
    if (x >= blur.width || y >= blur.height) {
        return;
    }

    let radius = blur.radius;
    if (radius <= 0) {
        blur_dst[y * blur.width + x] = blur_src[y * blur.width + x];
        return;
    }

    let weight = 16777216u / u32(2 * radius + 1);
    let core = u32(2 * radius + 1) * weight;
    let correction = (16777216u - core) / 2u;

    var accumulator = vec4<u32>(0u);
    var total = 0u;
    for (var k: i32 = -radius; k <= radius; k = k + 1) {
        let sx = clamp(i32(x) + k, 0, i32(blur.width) - 1);
        accumulator = accumulator + unpack_rgba(blur_src[y * blur.width + u32(sx)]);
        total = total + 1u;
    }

    let mean = accumulator / max(total, 1u);
    let left = unpack_rgba(blur_src[y * blur.width + u32(clamp(i32(x) - radius, 0, i32(blur.width) - 1))]);
    let right = unpack_rgba(blur_src[y * blur.width + u32(clamp(i32(x) + radius, 0, i32(blur.width) - 1))]);
    let edge = (left + right) * correction;

    blur_dst[y * blur.width + x] = pack_rgba((mean * weight + edge) >> vec4<u32>(24u));
}

/// One vertical box blur pass.
@compute @workgroup_size(16, 16)
fn blur_v(@builtin(global_invocation_id) gid: vec3<u32>) {
    let x = gid.x;
    let y = gid.y;
    if (x >= blur.width || y >= blur.height) {
        return;
    }

    let radius = blur.radius;
    if (radius <= 0) {
        blur_dst[y * blur.width + x] = blur_src[y * blur.width + x];
        return;
    }

    let weight = 16777216u / u32(2 * radius + 1);
    let core = u32(2 * radius + 1) * weight;
    let correction = (16777216u - core) / 2u;

    var accumulator = vec4<u32>(0u);
    var total = 0u;
    for (var k: i32 = -radius; k <= radius; k = k + 1) {
        let sy = clamp(i32(y) + k, 0, i32(blur.height) - 1);
        accumulator = accumulator + unpack_rgba(blur_src[u32(sy) * blur.width + x]);
        total = total + 1u;
    }

    let mean = accumulator / max(total, 1u);
    let top = unpack_rgba(blur_src[u32(clamp(i32(y) - radius, 0, i32(blur.height) - 1)) * blur.width + x]);
    let bottom = unpack_rgba(blur_src[u32(clamp(i32(y) + radius, 0, i32(blur.height) - 1)) * blur.width + x]);
    let edge = (top + bottom) * correction;

    blur_dst[y * blur.width + x] = pack_rgba((mean * weight + edge) >> vec4<u32>(24u));
}
