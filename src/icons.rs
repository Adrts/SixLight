use std::io::Cursor;
use tray_icon::Icon;

const OK_PNG: &[u8] = include_bytes!("../assets/icon-ok-32.png");
const FAIL_PNG: &[u8] = include_bytes!("../assets/icon-fail-32.png");
const UNKNOWN_PNG: &[u8] = include_bytes!("../assets/icon-unknown-32.png");

pub fn ok() -> Icon {
    decode(OK_PNG)
}

pub fn fail() -> Icon {
    decode(FAIL_PNG)
}

pub fn unknown() -> Icon {
    decode(UNKNOWN_PNG)
}

fn decode(bytes: &[u8]) -> Icon {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("invalid PNG asset");
    let mut buf = vec![0; reader.output_buffer_size().expect("PNG too large")];
    let info = reader.next_frame(&mut buf).expect("failed to decode PNG");
    assert!(info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight);
    buf.truncate(info.buffer_size());
    Icon::from_rgba(buf, info.width, info.height).expect("invalid icon data")
}
