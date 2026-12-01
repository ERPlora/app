//! The QR drawn into the image.

use super::{offset, Strip};
use crate::escpos::builder::Align;
use qrcode::{Color, EcLevel, QrCode};

/// The white margin a reader needs around the symbol, in modules (ISO/IEC 18004).
const QUIET_ZONE_MODULES: usize = 4;

/// The symbol at the module size the printer's own command would use, with its quiet zone; on a
/// roll too narrow for it, the largest whole module that fits.
pub(super) fn strip(
    data: &str,
    module_dots: u8,
    align: Align,
    width: usize,
) -> crate::Result<Strip> {
    let code = QrCode::with_error_correction_level(data.as_bytes(), EcLevel::M).map_err(|e| {
        crate::PeripheralError::InvalidPayload(format!("a QR code cannot carry this data: {e}"))
    })?;
    let symbol = code.width();
    let modules = symbol + 2 * QUIET_ZONE_MODULES;
    let module = usize::from(module_dots).min(width / modules).max(1);
    let side = modules * module;
    let left = offset(align, width, side);
    let mut strip = Strip::new(width, side);
    for (i, color) in code.to_colors().iter().enumerate() {
        if *color == Color::Dark {
            let (x, y) = (
                i % symbol + QUIET_ZONE_MODULES,
                i / symbol + QUIET_ZONE_MODULES,
            );
            strip.fill(left + x * module, y * module, module, module);
        }
    }
    Ok(strip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_symbol_keeps_its_module_size_and_its_quiet_zone() {
        let strip = strip("https://erplora.com", 4, Align::Center, 576).expect("a short URL fits");
        let modules = QrCode::with_error_correction_level(b"https://erplora.com", EcLevel::M)
            .unwrap()
            .width()
            + 8;
        assert_eq!(
            strip.height,
            modules * 4,
            "whole modules of four dots, quiet zone included"
        );
        let left = (576 - modules * 4) / 2;
        let quiet = |x: usize, y: usize| !strip.get(x, y);
        assert!(
            (0..16).all(|d| quiet(left + d, 16 + d) && quiet(left + 16 + d, d)),
            "a white margin"
        );
        assert!(
            strip.get(left + 16, 16),
            "the finder pattern starts after the margin"
        );
    }

    #[test]
    fn data_no_qr_can_carry_is_an_error_not_a_blank() {
        let err = strip(&"x".repeat(3000), 4, Align::Center, 576).expect_err("too long");
        assert_eq!(err.code(), "invalid_payload");
    }
}
