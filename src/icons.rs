use std::error::Error;
use std::io::Cursor;
use tray_icon::Icon;

const OK_PNG: &[u8] = include_bytes!("../assets/icon-ok-32.png");
const FAIL_PNG: &[u8] = include_bytes!("../assets/icon-fail-32.png");
const UNKNOWN_PNG: &[u8] = include_bytes!("../assets/icon-unknown-32.png");

pub struct Icons {
    pub ok: Icon,
    pub fail: Icon,
    pub unknown: Icon,
}

/// 启动时一次性解码三张图标并复用，避免每次状态变化重复解析 PNG、创建和销毁 GDI 对象。
pub fn load() -> Result<Icons, Box<dyn Error>> {
    Ok(Icons {
        ok: decode(OK_PNG)?,
        fail: decode(FAIL_PNG)?,
        unknown: decode(UNKNOWN_PNG)?,
    })
}

fn decode(bytes: &[u8]) -> Result<Icon, Box<dyn Error>> {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info()?;
    let output_size = reader.output_buffer_size().ok_or("PNG 尺寸无效")?;
    let mut buf = vec![0; output_size];
    let info = reader.next_frame(&mut buf)?;

    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err("图标必须是 RGBA8 格式的 PNG".into());
    }
    if info.width != 32 || info.height != 32 || info.buffer_size() != 32 * 32 * 4 {
        return Err("图标尺寸必须是 32×32".into());
    }

    buf.truncate(info.buffer_size());
    Ok(Icon::from_rgba(buf, info.width, info.height)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icons_decode_once() {
        load().expect("embedded icons should be valid RGBA8 32x32 PNGs");
    }

    #[test]
    fn decode_rejects_corrupt_or_non_rgba_data_without_panic() {
        assert!(decode(b"not a png").is_err());

        let mut encoded = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut encoded, 32, 32);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[0; 32 * 32 * 3]).unwrap();
        }
        assert!(decode(&encoded).is_err());
    }
}
