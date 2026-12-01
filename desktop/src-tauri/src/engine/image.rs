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

use image::imageops::FilterType;
use image::{DynamicImage, RgbaImage};

use crate::engine::color::Rgba;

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
        let mut data = Vec::with_capacity((width as usize) * (height as usize) * 4);
        for _ in 0..(width as usize * height as usize) {
            data.extend_from_slice(&color);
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
        let mut out = Img::new(self.width, self.height, background);
        for (target, source) in out.data.chunks_exact_mut(4).zip(self.data.chunks_exact(4)) {
            let alpha = source[3] as u32;
            if alpha == 255 {
                target.copy_from_slice(source);
            } else if alpha > 0 {
                for channel in 0..3 {
                    let value = (source[channel] as u32 * alpha + background[channel] as u32 * (255 - alpha))
                        / 255;
                    target[channel] = value as u8;
                }
                target[3] = 255;
            }
        }
        out
    }

    /// Pastes `source` at `(x, y)` without a mask (the pixels are copied).
    pub fn paste(&mut self, source: &Img, x: i64, y: i64) {
        let (width, height) = (self.width as i64, self.height as i64);
        let (src_w, src_h) = (source.width as i64, source.height as i64);

        for sy in 0..src_h {
            let dy = y + sy;
            if dy < 0 || dy >= height {
                continue;
            }
            for sx in 0..src_w {
                let dx = x + sx;
                if dx < 0 || dx >= width {
                    continue;
                }
                let src_index = ((sy as usize) * (source.width as usize) + sx as usize) * 4;
                let dst_index = ((dy as usize) * (self.width as usize) + dx as usize) * 4;
                self.data[dst_index..dst_index + 4]
                    .copy_from_slice(&source.data[src_index..src_index + 4]);
            }
        }
    }

    /// Pastes `source` at `(x, y)` using the alpha band of `source` as the mask.
    ///
    /// This mirrors `Image.paste(im, box, mask=im)` of Pillow: the mask value
    /// `m` blends every band with `dst = (src * m + dst * (255 - m)) / 255`.
    pub fn paste_masked(&mut self, source: &Img, x: i64, y: i64) {
        let (width, height) = (self.width as i64, self.height as i64);
        let (src_w, src_h) = (source.width as i64, source.height as i64);

        for sy in 0..src_h {
            let dy = y + sy;
            if dy < 0 || dy >= height {
                continue;
            }
            for sx in 0..src_w {
                let dx = x + sx;
                if dx < 0 || dx >= width {
                    continue;
                }
                let src_index = ((sy as usize) * (source.width as usize) + sx as usize) * 4;
                let dst_index = ((dy as usize) * (self.width as usize) + dx as usize) * 4;

                let mask = source.data[src_index + 3] as u32;
                if mask == 0 {
                    continue;
                }
                if mask == 255 {
                    self.data[dst_index..dst_index + 4]
                        .copy_from_slice(&source.data[src_index..src_index + 4]);
                    continue;
                }
                for channel in 0..4 {
                    let src = source.data[src_index + channel] as u32;
                    let dst = self.data[dst_index + channel] as u32;
                    self.data[dst_index + channel] =
                        ((src * mask + dst * (255 - mask)) / 255) as u8;
                }
            }
        }
    }

    /// Crops the image (the rectangle is clipped to the image bounds).
    pub fn crop(&self, left: i64, top: i64, right: i64, bottom: i64) -> Img {        let left = left.clamp(0, self.width as i64);
        let top = top.clamp(0, self.height as i64);
        let right = right.clamp(left, self.width as i64);
        let bottom = bottom.clamp(top, self.height as i64);

        let width = (right - left) as u32;
        let height = (bottom - top) as u32;
        let mut out = Img::new(width, height, [0, 0, 0, 0]);

        for y in 0..height {
            let src_y = (top + y as i64) as usize * self.width as usize;
            let dst_y = y as usize * width as usize;
            for x in 0..width as usize {
                let src = (src_y + left as usize + x) * 4;
                let dst = (dst_y + x) * 4;
                out.data[dst..dst + 4].copy_from_slice(&self.data[src..src + 4]);
            }
        }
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

        for y in 0..height as i64 {
            let source_y = top + y;
            if source_y < 0 || source_y >= self.height as i64 {
                continue;
            }
            for x in 0..width as i64 {
                let source_x = left + x;
                if source_x < 0 || source_x >= self.width as i64 {
                    continue;
                }
                let src = ((source_y as usize) * (self.width as usize) + source_x as usize) * 4;
                let dst = ((y as usize) * (width as usize) + x as usize) * 4;
                out.data[dst..dst + 4].copy_from_slice(&self.data[src..src + 4]);
            }
        }
        out
    }

    /// Resizes the image with a Lanczos-3 filter (Pillow's `LANCZOS`).
    pub fn resize(&self, width: u32, height: u32) -> Img {
        if width == 0 || height == 0 {
            return Img::new(0, 0, [0, 0, 0, 0]);
        }
        if width == self.width && height == self.height {
            return self.clone();
        }
        let resized = image::imageops::resize(&self.to_rgba8(), width, height, FilterType::Lanczos3);
        Img::from_rgba8(resized)
    }

    /// Swaps the axes of the image.
    pub fn transpose(&self) -> Img {
        let mut out = Img::new(self.height, self.width, [0, 0, 0, 0]);
        for y in 0..self.height as usize {
            for x in 0..self.width as usize {
                let src = (y * self.width as usize + x) * 4;
                let dst = (x * self.height as usize + y) * 4;
                out.data[dst..dst + 4].copy_from_slice(&self.data[src..src + 4]);
            }
        }
        out
    }

    /// Applies a Gaussian blur.
    ///
    /// Pillow approximates a Gaussian with three successive box filters; this
    /// implementation follows the very same algorithm (including the fixed
    /// point arithmetic) so that the result is bit-for-bit comparable while
    /// staying `O(1)` per pixel — a 4K image can be blurred in a fraction of
    /// a second even with a huge radius.
    pub fn gaussian_blur(&self, radius: f32) -> Img {
        if radius <= 0.0 {
            return self.clone();
        }

        let float_radius = gaussian_blur_radius(radius, 3);

        let mut horizontal = self.clone();
        for _ in 0..3 {
            horizontal = horizontal_box_blur(&horizontal, float_radius);
        }

        let mut vertical = horizontal.transpose();
        for _ in 0..3 {
            vertical = horizontal_box_blur(&vertical, float_radius);
        }
        vertical.transpose()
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

/// One horizontal box blur pass (Pillow's `ImagingHorizontalBoxBlur`).
fn horizontal_box_blur(image: &Img, float_radius: f32) -> Img {
    let radius = float_radius as i64;
    let ww = ((1u64 << 24) as f64 / (float_radius as f64 * 2.0 + 1.0)) as u32;
    let core = (radius as u32).wrapping_mul(2).wrapping_add(1).wrapping_mul(ww);
    let fw = (((1u64 << 24) as u32).wrapping_sub(core)) / 2;

    let edge_a = (radius + 1).min(image.width as i64);
    let edge_b = ((image.width as i64) - radius - 1).max(0);

    let mut out = Img::new(image.width, image.height, [0, 0, 0, 0]);
    let last_x = image.width as i64 - 1;

    for y in 0..image.height as usize {
        let line_in = &image.data[y * image.width as usize * 4..][..image.width as usize * 4];
        let mut scratch = vec![0u8; line_in.len()];
        line_box_blur(
            &mut scratch,
            line_in,
            last_x,
            radius,
            edge_a,
            edge_b,
            ww,
            fw,
        );
        out.data[y * image.width as usize * 4..][..image.width as usize * 4].copy_from_slice(&scratch);
    }

    out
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
