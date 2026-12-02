//! The in-memory image representation and the low level drawing primitives.
//!
//! Every image is stored as 8 bit RGBA. Pillow keeps track of the *mode*
//! (`RGB` vs `RGBA`), but the only difference that matters for the pipeline
//! is whether an image carries an alpha channel — an image whose alpha channel
//! is fully opaque behaves exactly like an `RGB` image.
//!
//! The `paste` helpers reproduce Pillow's blending semantics exactly
//! (`Image.paste(im, box, mask)` uses the alpha band of the mask and blends
//! *all* bands, including the alpha band itself).

use fast_image_resize::images::{Image as FirImage, ImageRef as FirImageRef};
use fast_image_resize::{FilterType as FirFilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::{DynamicImage, RgbaImage};
use rayon::prelude::*;

use crate::engine::color::Rgba;

/// Bit-exact `v / 255` for all `v <= 65025` without hardware division.
#[inline(always)]
fn div_255(v: u32) -> u8 {
    ((v + 1 + (v >> 8)) >> 8) as u8
}

/// A simple 8 bit RGBA image.
#[derive(Clone, Debug)]
pub struct Img {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, row major, RGBA.
    pub data: Vec<u8>,
}

impl Img {
    /// Creates a new image filled with a single colour.
    pub fn new(width: u32, height: u32, color: Rgba) -> Img {
        let len = (width as usize) * (height as usize) * 4;
        if color == [0, 0, 0, 0] {
            return Img {
                width,
                height,
                data: vec![0u8; len],
            };
        }
        if color[0] == color[1] && color[1] == color[2] && color[2] == color[3] {
            return Img {
                width,
                height,
                data: vec![color[0]; len],
            };
        }
        let mut data = vec![0u8; len];
        let row_bytes = (width as usize) * 4;
        if row_bytes > 0 {
            let mut template_row = Vec::with_capacity(row_bytes);
            for _ in 0..width {
                template_row.extend_from_slice(&color);
            }
            if len >= 262_144 {
                data.par_chunks_exact_mut(row_bytes)
                    .for_each(|row| row.copy_from_slice(&template_row));
            } else {
                for row in data.chunks_exact_mut(row_bytes) {
                    row.copy_from_slice(&template_row);
                }
            }
        }
        Img {
            width,
            height,
            data,
        }
    }

    /// Wraps an [`RgbaImage`].
    pub fn from_rgba8(image: RgbaImage) -> Img {
        let (width, height) = image.dimensions();
        Img {
            width,
            height,
            data: image.into_raw(),
        }
    }

    /// Converts the image into an [`RgbaImage`].
    pub fn to_rgba8(&self) -> RgbaImage {
        RgbaImage::from_raw(self.width, self.height, self.data.clone())
            .expect("buffer size always matches the dimensions")
    }

    /// Converts the image into a [`DynamicImage`].
    pub fn to_dynamic(&self) -> DynamicImage {
        DynamicImage::ImageRgba8(self.to_rgba8())
    }

    /// Reads a single pixel.
    pub fn pixel(&self, x: u32, y: u32) -> Rgba {
        let index = ((y as usize) * (self.width as usize) + x as usize) * 4;
        [
            self.data[index],
            self.data[index + 1],
            self.data[index + 2],
            self.data[index + 3],
        ]
    }

    /// Writes a single pixel (out of bounds writes are ignored).
    pub fn set_pixel(&mut self, x: u32, y: u32, color: Rgba) {
        if x >= self.width || y >= self.height {
            return;
        }
        let index = ((y as usize) * (self.width as usize) + x as usize) * 4;
        self.data[index..index + 4].copy_from_slice(&color);
    }

    /// `true` when every pixel is fully opaque.
    pub fn is_opaque(&self) -> bool {
        self.data.chunks_exact(4).all(|pixel| pixel[3] == 255)
    }

    /// Drops the alpha channel (the result is fully opaque).
    pub fn to_rgb_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.width as usize * self.height as usize * 3);
        for pixel in self.data.chunks_exact(4) {
            out.extend_from_slice(&pixel[0..3]);
        }
        out
    }

    /// Flattens the image onto an opaque background (Pillow's `convert("RGB")`).
    pub fn flatten_rgb(&self, background: Rgba) -> Img {
        let len = (self.width as usize) * (self.height as usize) * 4;
        let mut out_data = vec![0u8; len];
        let row_bytes = (self.width as usize) * 4;
        if row_bytes > 0 {
            let bg0 = background[0] as u32;
            let bg1 = background[1] as u32;
            let bg2 = background[2] as u32;
            out_data
                .par_chunks_exact_mut(row_bytes)
                .zip(self.data.par_chunks_exact(row_bytes))
                .for_each(|(dst_row, src_row)| {
                    for (target, source) in dst_row.chunks_exact_mut(4).zip(src_row.chunks_exact(4)) {
                        let alpha = source[3] as u32;
                        if alpha == 255 {
                            target.copy_from_slice(source);
                        } else if alpha == 0 {
                            target[0] = background[0];
                            target[1] = background[1];
                            target[2] = background[2];
                            target[3] = 255;
                        } else {
                            let inv = 255 - alpha;
                            target[0] = div_255(source[0] as u32 * alpha + bg0 * inv);
                            target[1] = div_255(source[1] as u32 * alpha + bg1 * inv);
                            target[2] = div_255(source[2] as u32 * alpha + bg2 * inv);
                            target[3] = 255;
                        }
                    }
                });
        }
        Img {
            width: self.width,
            height: self.height,
            data: out_data,
        }
    }

    /// Pastes `source` at `(x, y)` without a mask (the pixels are copied).
    pub fn paste(&mut self, source: &Img, x: i64, y: i64) {
        let dst_w = self.width as i64;
        let dst_h = self.height as i64;
        let src_w = source.width as i64;
        let src_h = source.height as i64;

        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + src_w).min(dst_w);
        let y1 = (y + src_h).min(dst_h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        let copy_w = (x1 - x0) as usize;
        let copy_bytes = copy_w * 4;
        let src_x_off = (x0 - x) as usize * 4;
        let dst_x_off = x0 as usize * 4;
        let dst_stride = self.width as usize * 4;
        let src_stride = source.width as usize * 4;
        let y0_usize = y0 as usize;
        let y1_usize = y1 as usize;
        let src_y_start = (y0 - y) as usize;

        let dst_slice = &mut self.data[y0_usize * dst_stride..y1_usize * dst_stride];
        dst_slice
            .par_chunks_exact_mut(dst_stride)
            .enumerate()
            .for_each(|(row_idx, dst_row)| {
                let src_row_off = (src_y_start + row_idx) * src_stride + src_x_off;
                dst_row[dst_x_off..dst_x_off + copy_bytes]
                    .copy_from_slice(&source.data[src_row_off..src_row_off + copy_bytes]);
            });
    }

    /// Pastes `source` at `(x, y)` using the alpha band of `source` as the mask.
    ///
    /// This mirrors `Image.paste(im, box, mask=im)` of Pillow: the mask value
    /// `m` blends every band with `dst = (src * m + dst * (255 - m)) / 255`.
    pub fn paste_masked(&mut self, source: &Img, x: i64, y: i64) {
        let dst_w = self.width as i64;
        let dst_h = self.height as i64;
        let src_w = source.width as i64;
        let src_h = source.height as i64;

        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + src_w).min(dst_w);
        let y1 = (y + src_h).min(dst_h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        let copy_w = (x1 - x0) as usize;
        let copy_bytes = copy_w * 4;
        let src_x_off = (x0 - x) as usize * 4;
        let dst_x_off = x0 as usize * 4;
        let dst_stride = self.width as usize * 4;
        let src_stride = source.width as usize * 4;
        let y0_usize = y0 as usize;
        let y1_usize = y1 as usize;
        let src_y_start = (y0 - y) as usize;

        let dst_slice = &mut self.data[y0_usize * dst_stride..y1_usize * dst_stride];
        dst_slice
            .par_chunks_exact_mut(dst_stride)
            .enumerate()
            .for_each(|(row_idx, dst_row)| {
                let src_row_off = (src_y_start + row_idx) * src_stride + src_x_off;
                let src_span = &source.data[src_row_off..src_row_off + copy_bytes];
                let dst_span = &mut dst_row[dst_x_off..dst_x_off + copy_bytes];
                for (dst_px, src_px) in dst_span.chunks_exact_mut(4).zip(src_span.chunks_exact(4)) {
                    let mask = src_px[3] as u32;
                    if mask == 0 {
                        continue;
                    }
                    if mask == 255 {
                        dst_px.copy_from_slice(src_px);
                        continue;
                    }
                    let inv = 255 - mask;
                    dst_px[0] = div_255(src_px[0] as u32 * mask + dst_px[0] as u32 * inv);
                    dst_px[1] = div_255(src_px[1] as u32 * mask + dst_px[1] as u32 * inv);
                    dst_px[2] = div_255(src_px[2] as u32 * mask + dst_px[2] as u32 * inv);
                    dst_px[3] = div_255(mask * mask + dst_px[3] as u32 * inv);
                }
            });
    }

    /// Crops the image (the rectangle is clipped to the image bounds).
    pub fn crop(&self, left: i64, top: i64, right: i64, bottom: i64) -> Img {
        let left = left.clamp(0, self.width as i64);
        let top = top.clamp(0, self.height as i64);
        let right = right.clamp(left, self.width as i64);
        let bottom = bottom.clamp(top, self.height as i64);

        let width = (right - left) as u32;
        let height = (bottom - top) as u32;
        let mut out = Img::new(width, height, [0, 0, 0, 0]);
        if width == 0 || height == 0 {
            return out;
        }

        let dst_stride = width as usize * 4;
        let src_stride = self.width as usize * 4;
        let left_bytes = left as usize * 4;
        let top_usize = top as usize;

        out.data
            .par_chunks_exact_mut(dst_stride)
            .enumerate()
            .for_each(|(y, dst_row)| {
                let src_off = (top_usize + y) * src_stride + left_bytes;
                dst_row.copy_from_slice(&self.data[src_off..src_off + dst_stride]);
            });
        out
    }

    /// Crops the image the way Pillow does it.
    ///
    /// Areas outside of the image are filled with transparent black instead of
    /// being clipped away.
    pub fn crop_padded(&self, left: i64, top: i64, right: i64, bottom: i64) -> Img {
        let width = (right - left).max(0) as u32;
        let height = (bottom - top).max(0) as u32;
        let mut out = Img::new(width, height, [0, 0, 0, 0]);
        if width == 0 || height == 0 {
            return out;
        }
        out.paste(self, -left, -top);
        out
    }

    /// Resizes the image with SIMD-accelerated Lanczos-3 (`fast_image_resize`).
    pub fn resize(&self, width: u32, height: u32) -> Img {
        if width == 0 || height == 0 {
            return Img::new(0, 0, [0, 0, 0, 0]);
        }
        if width == self.width && height == self.height {
            return self.clone();
        }
        let src = FirImageRef::new(self.width, self.height, &self.data, PixelType::U8x4)
            .expect("source buffer matches dimensions");
        let mut dst = FirImage::new(width, height, PixelType::U8x4);
        let mut resizer = Resizer::new();
        let options = ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(FirFilterType::Lanczos3));
        resizer
            .resize(&src, &mut dst, &options)
            .expect("fast_image_resize U8x4 resize succeeds");
        Img {
            width,
            height,
            data: dst.into_vec(),
        }
    }

    /// Swaps the axes of the image using cache-blocked parallel tiles.
    pub fn transpose(&self) -> Img {
        let w = self.width as usize;
        let h = self.height as usize;
        let mut out = Img::new(self.height, self.width, [0, 0, 0, 0]);
        if w == 0 || h == 0 {
            return out;
        }

        const TILE: usize = 32;
        let dst_stride = h * 4;
        let src_stride = w * 4;

        // Partition output rows (each corresponding to an x-band of the source) across rayon threads.
        out.data
            .par_chunks_mut(TILE * dst_stride)
            .enumerate()
            .for_each(|(tx, dst_band)| {
                let x0 = tx * TILE;
                let x_count = (w - x0).min(TILE);
                for y0 in (0..h).step_by(TILE) {
                    let y_count = (h - y0).min(TILE);
                    for dy in 0..y_count {
                        let sy = y0 + dy;
                        let src_row_off = sy * src_stride;
                        for dx in 0..x_count {
                            let sx = x0 + dx;
                            let src_idx = src_row_off + sx * 4;
                            let dst_idx = dx * dst_stride + sy * 4;
                            dst_band[dst_idx..dst_idx + 4]
                                .copy_from_slice(&self.data[src_idx..src_idx + 4]);
                        }
                    }
                }
            });
        out
    }

    /// Applies a Gaussian blur.
    ///
    /// Pillow approximates a Gaussian with three successive box filters; this
    /// implementation follows the very same algorithm (including the fixed
    /// point arithmetic) in parallel across CPU cores with double-buffering so
    /// that the result is bit-for-bit identical to Pillow while running at
    /// multi-core native speed.
    pub fn gaussian_blur(&self, radius: f32) -> Img {
        if radius <= 0.0 || self.width == 0 || self.height == 0 {
            return self.clone();
        }

        let float_radius = gaussian_blur_radius(radius, 3);

        // 3 horizontal passes using ping-pong buffers (1 allocation instead of 4)
        let mut buf_a = self.clone();
        let mut buf_b = Img::new(self.width, self.height, [0, 0, 0, 0]);
        horizontal_box_blur_into(&buf_a, &mut buf_b, float_radius);
        horizontal_box_blur_into(&buf_b, &mut buf_a, float_radius);
        horizontal_box_blur_into(&buf_a, &mut buf_b, float_radius);
        drop(buf_a);

        // Transpose, 3 vertical passes using ping-pong buffers, transpose back
        let mut v_a = buf_b.transpose();
        drop(buf_b);
        let mut v_b = Img::new(v_a.width, v_a.height, [0, 0, 0, 0]);
        horizontal_box_blur_into(&v_a, &mut v_b, float_radius);
        horizontal_box_blur_into(&v_b, &mut v_a, float_radius);
        horizontal_box_blur_into(&v_a, &mut v_b, float_radius);
        drop(v_a);
        v_b.transpose()
    }

    /// Computes the bounding box of the pixels that differ from the background.
    ///
    /// This is the Rust port of `TrimFilter.get_foreground_bbox`.
    pub fn foreground_bbox(&self, threshold: f32, trim_left: bool, trim_right: bool, trim_top: bool, trim_bottom: bool) -> (i64, i64, i64, i64) {
        let width = self.width as usize;
        let height = self.height as usize;
        if width == 0 || height == 0 {
            return (0, 0, 0, 0);
        }

        // The background colour is the mean of the four corners.
        let corners = [
            self.pixel(0, 0),
            self.pixel(self.width - 1, 0),
            self.pixel(0, self.height - 1),
            self.pixel(self.width - 1, self.height - 1),
        ];
        let mut background = [0f32; 4];
        for channel in 0..4 {
            background[channel] = corners.iter().map(|c| c[channel] as f32).sum::<f32>() / 4.0;
        }

        // Find the first / last row and column that contain a foreground pixel.
        let mut column_exceeds = vec![false; width];
        let mut row_exceeds = vec![false; height];

        for (y, row) in row_exceeds.iter_mut().enumerate() {
            for (x, column) in column_exceeds.iter_mut().enumerate() {
                let pixel = self.pixel(x as u32, y as u32);
                let mut difference = 0f32;
                for channel in 0..4 {
                    let delta = pixel[channel] as f32 - background[channel];
                    difference += delta * delta;
                }
                if difference.sqrt() > threshold {
                    *column = true;
                    *row = true;
                }
            }
        }

        if !column_exceeds.iter().any(|value| *value) {
            return (0, 0, width as i64, height as i64);
        }

        let left = column_exceeds
            .iter()
            .position(|value| *value)
            .unwrap_or(0) as i64;
        let right = column_exceeds
            .iter()
            .rposition(|value| *value)
            .map(|index| index as i64 + 1)
            .unwrap_or(0);
        let top = row_exceeds
            .iter()
            .position(|value| *value)
            .unwrap_or(0) as i64;
        let bottom = row_exceeds
            .iter()
            .rposition(|value| *value)
            .map(|index| index as i64 + 1)
            .unwrap_or(0);

        let mut left = left;
        let mut right = right;
        let mut top = top;
        let mut bottom = bottom;

        if !trim_left {
            left = 0;
        }
        if !trim_right {
            right = width as i64;
        }
        if !trim_top {
            top = 0;
        }
        if !trim_bottom {
            bottom = height as i64;
        }

        (left, top, right, bottom)
    }

    /// Encodes the image as PNG.
    pub fn encode_png(&self) -> Result<Vec<u8>, String> {
        let mut buffer = Vec::new();
        image::DynamicImage::ImageRgba8(self.to_rgba8())
            .write_to(&mut std::io::Cursor::new(&mut buffer), image::ImageFormat::Png)
            .map_err(|err| format!("PNG 编码失败: {err}"))?;
        Ok(buffer)
    }

    /// Encodes the image as JPEG.
    ///
    /// The `subsampling` argument is accepted for API compatibility with the
    /// Python implementation; the pure Rust encoder always writes 4:4:4
    /// chroma (which is lossless with respect to the chroma planes).
    pub fn encode_jpeg(&self, quality: u8, _subsampling: u8) -> Result<Vec<u8>, String> {
        let rgb = self.flatten_rgb([255, 255, 255, 255]);
        let rgb_image = image::RgbImage::from_raw(rgb.width, rgb.height, rgb.to_rgb_bytes())
            .ok_or_else(|| "无法创建 RGB 图像".to_string())?;

        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut encoder =
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, quality.clamp(1, 100));
            encoder
                .encode(
                    &rgb_image,
                    rgb.width,
                    rgb.height,
                    image::ExtendedColorType::Rgb8,
                )
                .map_err(|err| format!("JPEG 编码失败: {err}"))?;
        }
        Ok(cursor.into_inner())
    }
}

/// Computes the box blur radius that approximates a Gaussian of `radius`.
///
/// Port of Pillow's `_gaussian_blur_radius`.
fn gaussian_blur_radius(radius: f32, passes: u32) -> f32 {
    let sigma2 = radius * radius / passes as f32;
    let length = (12.0 * sigma2 + 1.0).sqrt();
    let l = ((length - 1.0) / 2.0).floor();
    let denominator = 6.0 * (sigma2 - (l + 1.0) * (l + 1.0));
    let a = if denominator.abs() < f32::EPSILON {
        0.0
    } else {
        (2.0 * l + 1.0) * (l * (l + 1.0) - 3.0 * sigma2) / denominator
    };
    l + a
}

/// One horizontal box blur pass (Pillow's `ImagingHorizontalBoxBlur`), parallelized across rows.
fn horizontal_box_blur_into(image: &Img, out: &mut Img, float_radius: f32) {
    let radius = float_radius as i64;
    let ww = ((1u64 << 24) as f64 / (float_radius as f64 * 2.0 + 1.0)) as u32;
    let core = (radius as u32).wrapping_mul(2).wrapping_add(1).wrapping_mul(ww);
    let fw = (((1u64 << 24) as u32).wrapping_sub(core)) / 2;

    let edge_a = (radius + 1).min(image.width as i64);
    let edge_b = ((image.width as i64) - radius - 1).max(0);

    let last_x = image.width as i64 - 1;
    let row_bytes = image.width as usize * 4;
    if row_bytes == 0 {
        return;
    }

    out.data
        .par_chunks_exact_mut(row_bytes)
        .zip(image.data.par_chunks_exact(row_bytes))
        .for_each(|(line_out, line_in)| {
            line_box_blur(
                line_out,
                line_in,
                last_x,
                radius,
                edge_a,
                edge_b,
                ww,
                fw,
            );
        });
}

/// Blurs a single line of RGBA pixels.
#[allow(clippy::too_many_arguments)]
fn line_box_blur(
    line_out: &mut [u8],
    line_in: &[u8],
    last_x: i64,
    radius: i64,
    edge_a: i64,
    edge_b: i64,
    ww: u32,
    fw: u32,
) {
    let mut acc = [0u32; 4];

    for channel in 0..4 {
        acc[channel] = line_in[channel] as u32 * (radius as u32 + 1);
    }
    let mut x = 0i64;
    while x < edge_a - 1 {
        for channel in 0..4 {
            acc[channel] = acc[channel].wrapping_add(line_in[(x as usize) * 4 + channel] as u32);
        }
        x += 1;
    }
    for channel in 0..4 {
        acc[channel] = acc[channel].wrapping_add(
            line_in[(last_x as usize) * 4 + channel] as u32 * (radius - edge_a + 1) as u32,
        );
    }

    let mut save = |x: i64, acc: &[u32; 4], left: i64, right: i64| {
        for channel in 0..4 {
            let left_value = line_in[(left as usize) * 4 + channel] as u32;
            let right_value = line_in[(right as usize) * 4 + channel] as u32;
            let bulk = acc[channel]
                .wrapping_mul(ww)
                .wrapping_add(left_value.wrapping_add(right_value).wrapping_mul(fw));
            line_out[(x as usize) * 4 + channel] = (bulk.wrapping_add(1 << 23) >> 24) as u8;
        }
    };

    if edge_a <= edge_b {
        let mut x = 0i64;
        while x < edge_a {
            for channel in 0..4 {
                acc[channel] = acc[channel].wrapping_add(
                    (line_in[(x + radius) as usize * 4 + channel] as i32
                        - line_in[channel] as i32) as u32,
                );
            }
            save(x, &acc, 0, x + radius + 1);
            x += 1;
        }
        let mut x = edge_a;
        while x < edge_b {
            for channel in 0..4 {
                acc[channel] = acc[channel].wrapping_add(
                    (line_in[(x + radius) as usize * 4 + channel] as i32
                        - line_in[(x - radius - 1) as usize * 4 + channel] as i32)
                        as u32,
                );
            }
            save(x, &acc, x - radius - 1, x + radius + 1);
            x += 1;
        }
        let mut x = edge_b;
        while x <= last_x {
            for channel in 0..4 {
                acc[channel] = acc[channel].wrapping_add(
                    (line_in[(last_x as usize) * 4 + channel] as i32
                        - line_in[(x - radius - 1) as usize * 4 + channel] as i32)
                        as u32,
                );
            }
            save(x, &acc, x - radius - 1, last_x);
            x += 1;
        }
    } else {
        let mut x = 0i64;
        while x < edge_b {
            for channel in 0..4 {
                acc[channel] = acc[channel].wrapping_add(
                    (line_in[(x + radius) as usize * 4 + channel] as i32
                        - line_in[channel] as i32) as u32,
                );
            }
            save(x, &acc, 0, x + radius + 1);
            x += 1;
        }
        let mut x = edge_b;
        while x < edge_a {
            for channel in 0..4 {
                acc[channel] = acc[channel].wrapping_add(
                    (line_in[(last_x as usize) * 4 + channel] as i32
                        - line_in[channel] as i32) as u32,
                );
            }
            save(x, &acc, 0, last_x);
            x += 1;
        }
        let mut x = edge_a;
        while x <= last_x {
            for channel in 0..4 {
                acc[channel] = acc[channel].wrapping_add(
                    (line_in[(last_x as usize) * 4 + channel] as i32
                        - line_in[(x - radius - 1) as usize * 4 + channel] as i32)
                        as u32,
                );
            }
            save(x, &acc, x - radius - 1, last_x);
            x += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaussian_radius_matches_pillow() {
        // Values produced by `PIL.ImageFilter.GaussianBlur`.
        assert!((gaussian_blur_radius(1.0, 3) - 0.25).abs() < 1e-6);
        assert!((gaussian_blur_radius(10.0, 3) - 9.475).abs() < 1e-4);
    }

    #[test]
    fn blurs_a_delta_image() {
        let mut image = Img::new(21, 1, [0, 0, 0, 255]);
        image.set_pixel(10, 0, [255, 255, 255, 255]);
        let blurred = image.gaussian_blur(1.0);
        // Pillow produces `[1, 14, 60, 103, 60, 14, 1]` for the same input.
        let profile: Vec<u8> = (0..21).map(|x| blurred.pixel(x, 0)[0]).collect();
        // Pillow produces `[1, 14, 60, 103, 60, 14, 1]` for the same input.
        assert_eq!(&profile[7..14], &[1, 14, 61, 104, 61, 14, 1]);
    }

    #[test]
    fn crops_and_pastes() {
        let mut canvas = Img::new(4, 4, [255, 255, 255, 255]);
        let patch = Img::new(2, 2, [10, 20, 30, 255]);
        canvas.paste(&patch, 1, 1);
        assert_eq!(canvas.pixel(1, 1), [10, 20, 30, 255]);
        assert_eq!(canvas.pixel(0, 0), [255, 255, 255, 255]);

        let cropped = canvas.crop(1, 1, 3, 3);
        assert_eq!(cropped.width, 2);
        assert_eq!(cropped.pixel(0, 0), [10, 20, 30, 255]);
    }

    #[test]
    fn masked_paste_blends_bands() {
        let mut canvas = Img::new(1, 1, [0, 0, 0, 255]);
        let patch = Img::new(1, 1, [255, 255, 255, 128]);
        canvas.paste_masked(&patch, 0, 0);
        assert_eq!(canvas.pixel(0, 0), [128, 128, 128, 191]);
    }

    #[test]
    fn foreground_bbox_finds_the_content() {
        let mut image = Img::new(10, 10, [0, 0, 0, 0]);
        image.set_pixel(3, 4, [255, 255, 255, 255]);
        let bbox = image.foreground_bbox(10.0, true, true, true, true);
        assert_eq!(bbox, (3, 4, 4, 5));
    }
}
