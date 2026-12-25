#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageSize {
    pub width: i32,
    pub height: i32,
}

pub fn parse_dib_size(data: &[u8]) -> Option<ImageSize> {
    if data.len() < 40 {
        return None;
    }
    let header_size = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
    if header_size < 40 || header_size > data.len() {
        return None;
    }
    let raw_w = i32::from_le_bytes([data[4], data[5], data[6], data[7]]);
    let raw_h = i32::from_le_bytes([data[8], data[9], data[10], data[11]]);
    if raw_w == 0 || raw_h == 0 {
        return None;
    }
    let w = (raw_w as i64).abs();
    let h = (raw_h as i64).abs();
    if w > i32::MAX as i64 || h > i32::MAX as i64 {
        return None;
    }
    Some(ImageSize {
        width: w as i32,
        height: h as i32,
    })
}

pub fn fit_no_upscale(src_w: i32, src_h: i32, box_w: i32, box_h: i32) -> ImageSize {
    if src_w <= 0 || src_h <= 0 || box_w <= 0 || box_h <= 0 {
        return ImageSize {
            width: 1,
            height: 1,
        };
    }
    let mut dst_w = src_w;
    let mut dst_h = src_h;
    if dst_w > box_w {
        dst_h = (((box_w as i64) * (dst_h as i64)) / (dst_w as i64)).max(1) as i32;
        dst_w = box_w;
    }
    if dst_h > box_h {
        dst_w = (((box_h as i64) * (dst_w as i64)) / (dst_h as i64)).max(1) as i32;
        dst_h = box_h;
    }
    ImageSize {
        width: dst_w.max(1),
        height: dst_h.max(1),
    }
}

pub fn build_bmp_file(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < 40 {
        return None;
    }
    let dib_header_size = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]);
    let file_size = 14u32.checked_add(u32::try_from(dib.len()).ok()?)?;
    let pixel_offset = 14u32.checked_add(dib_header_size)?;
    let mut out = Vec::with_capacity(file_size as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&pixel_offset.to_le_bytes());
    out.extend_from_slice(dib);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_large_images_without_upscaling_small_ones() {
        assert_eq!(
            fit_no_upscale(40, 30, 300, 104),
            ImageSize {
                width: 40,
                height: 30
            }
        );
        let fitted = fit_no_upscale(1920, 1080, 300, 104);
        assert!(fitted.width <= 300 && fitted.height <= 104);
        assert!(fitted.width >= 1 && fitted.height >= 1);
    }
}
