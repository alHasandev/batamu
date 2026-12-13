use png::{BitDepth, ColorType, Encoder};
use qrcode::QrCode;
use qrcode::render::svg;

const QUIET_ZONE_MODULES: usize = 4;
const MODULE_PX: usize = 8;

#[derive(Debug, thiserror::Error)]
pub enum QrRenderError {
    #[error("Gagal menyusun matriks QR Code: {0}")]
    Encode(String),
    #[error("Gagal mengenkode gambar PNG QR Code: {0}")]
    Png(String),
}

pub fn build_visit_qr_payload(visit_code: &str) -> String {
    visit_code.trim().to_uppercase()
}

pub fn extract_visit_code(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let without_prefix = if trimmed.len() >= 4 && trimmed[..4].eq_ignore_ascii_case("PTD:") {
        trimmed[4..].trim()
    } else {
        trimmed
    };

    let code_part = if let Some(idx) = without_prefix.find("/lacak/") {
        let after = &without_prefix[idx + "/lacak/".len()..];
        let before_query = after.split(['?', '#']).next().unwrap_or(after);
        before_query.trim_matches('/').split('/').next().unwrap_or(before_query)
    } else {
        without_prefix
    };

    code_part.trim().to_uppercase()
}

pub fn render_svg(payload: &str) -> Result<String, QrRenderError> {
    let code = QrCode::new(payload.as_bytes()).map_err(|err| QrRenderError::Encode(err.to_string()))?;
    Ok(code
        .render()
        .min_dimensions(240, 240)
        .quiet_zone(true)
        .dark_color(svg::Color("#111827"))
        .light_color(svg::Color("#ffffff"))
        .build())
}

pub fn render_png(payload: &str) -> Result<Vec<u8>, QrRenderError> {
    let code = QrCode::new(payload.as_bytes()).map_err(|err| QrRenderError::Encode(err.to_string()))?;
    let width_modules = code.width();
    let total_modules = width_modules + (QUIET_ZONE_MODULES * 2);
    let img_size = total_modules * MODULE_PX;

    let mut pixels = vec![255u8; img_size * img_size];

    for y_mod in 0..width_modules {
        for x_mod in 0..width_modules {
            if code[(x_mod, y_mod)] == qrcode::Color::Dark {
                let start_x = (x_mod + QUIET_ZONE_MODULES) * MODULE_PX;
                let start_y = (y_mod + QUIET_ZONE_MODULES) * MODULE_PX;
                for dy in 0..MODULE_PX {
                    let row_offset = (start_y + dy) * img_size + start_x;
                    pixels[row_offset..row_offset + MODULE_PX].fill(0);
                }
            }
        }
    }

    let mut png_bytes = Vec::new();
    {
        let mut encoder = Encoder::new(&mut png_bytes, img_size as u32, img_size as u32);
        encoder.set_color(ColorType::Grayscale);
        encoder.set_depth(BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|err| QrRenderError::Png(err.to_string()))?;
        writer
            .write_image_data(&pixels)
            .map_err(|err| QrRenderError::Png(err.to_string()))?;
    }

    Ok(png_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_visit_code_from_raw_prefix_and_tracking_url() {
        assert_eq!(extract_visit_code("  vst-20261210-abcd12 "), "VST-20261210-ABCD12");
        assert_eq!(extract_visit_code("ptd:VST-20261210-ABCD12"), "VST-20261210-ABCD12");
        assert_eq!(
            extract_visit_code("https://batamu.banjarmasinkota.go.id/lacak/vst-20261210-abcd12?token=secret123"),
            "VST-20261210-ABCD12"
        );
        assert_eq!(extract_visit_code("/lacak/VST-123/qr"), "VST-123");
    }

    #[test]
    fn renders_valid_svg_and_png_payloads() {
        let payload = build_visit_qr_payload("vst-20261210-123456");
        assert_eq!(payload, "VST-20261210-123456");

        let svg_doc = render_svg(&payload).expect("svg should render");
        assert!(svg_doc.contains("<svg"));
        assert!(svg_doc.contains("</svg>"));

        let png_bytes = render_png(&payload).expect("png should render");
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png_bytes.len() > 100);
    }
}
