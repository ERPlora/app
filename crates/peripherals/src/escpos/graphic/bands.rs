//! The image sent in bands, with the command the profile names.

use super::{Dots, Strip};
use crate::escpos::native::RESET;
use crate::escpos::profile::GraphicCommand;

/// The tallest band sent in one command. A cheap printer with a small buffer drops or garbles a
/// tall image sent whole; ten lines of text at a time it keeps up with. A multiple of 24, so the
/// column command's 24-dot stripes divide it.
pub const BAND_DOTS: usize = 240;

/// The column command's stripe: 24 dots high, `ESC *` mode 33.
const STRIPE_DOTS: usize = 24;

/// Collects rows and sends each band as soon as it is full, so a long ticket never sits whole in
/// memory.
pub(super) struct BandWriter {
    command: GraphicCommand,
    width: usize,
    pending: Vec<u8>,
    out: Vec<u8>,
}

impl BandWriter {
    pub(super) fn new(command: GraphicCommand, width: usize) -> Self {
        Self {
            command,
            width,
            pending: Vec::new(),
            out: RESET.to_vec(),
        }
    }

    pub(super) fn finish(mut self) -> Vec<u8> {
        self.flush();
        self.out
    }

    fn row_bytes(&self) -> usize {
        self.width.div_ceil(8)
    }

    fn flush(&mut self) {
        if !self.pending.is_empty() {
            let rows = std::mem::take(&mut self.pending);
            self.send(&rows);
        }
    }

    fn send(&mut self, rows: &[u8]) {
        let height = rows.len() / self.row_bytes();
        let width = self.width;
        match self.command {
            GraphicCommand::Raster => {
                self.out.extend_from_slice(&[0x1d, 0x76, 0x30, 0]);
                self.out.extend_from_slice(&le(self.row_bytes()));
                self.out.extend_from_slice(&le(height));
                self.out.extend_from_slice(rows);
            }
            GraphicCommand::Graphics => {
                // Function 112 stores the image (monochrome, scale 1:1, colour 1); 50 prints it.
                self.out.extend_from_slice(&[0x1d, 0x28, 0x4c]);
                self.out.extend_from_slice(&le(10 + rows.len()));
                self.out.extend_from_slice(&[48, 112, 48, 1, 1, 49]);
                self.out.extend_from_slice(&le(width));
                self.out.extend_from_slice(&le(height));
                self.out.extend_from_slice(rows);
                self.out
                    .extend_from_slice(&[0x1d, 0x28, 0x4c, 2, 0, 48, 50]);
            }
            GraphicCommand::Column => self.send_columns(rows, height),
        }
    }

    /// `ESC *` prints one 24-dot stripe per line feed, so the line spacing becomes the stripe's
    /// height (`ESC 3 24`) for the band and goes back to the printer's default (`ESC 2`) after.
    fn send_columns(&mut self, rows: &[u8], height: usize) {
        let strip = Strip {
            width: self.width,
            height,
            bits: rows.to_vec(),
        };
        self.out.extend_from_slice(&[0x1b, 0x33, STRIPE_DOTS as u8]);
        for top in (0..height).step_by(STRIPE_DOTS) {
            self.out.extend_from_slice(&[0x1b, 0x2a, 33]);
            self.out.extend_from_slice(&le(self.width));
            for x in 0..self.width {
                for byte in 0..STRIPE_DOTS / 8 {
                    let dots = (0..8).filter(|bit| strip.get(x, top + byte * 8 + bit));
                    self.out
                        .push(dots.fold(0u8, |acc, bit| acc | (0x80 >> bit)));
                }
            }
            self.out.push(b'\n');
        }
        self.out.extend_from_slice(&[0x1b, 0x32]);
    }
}

impl Dots for BandWriter {
    fn rows(&mut self, strip: &Strip) {
        self.pending.extend_from_slice(&strip.bits);
        let band = BAND_DOTS * self.row_bytes();
        while self.pending.len() >= band {
            let rest = self.pending.split_off(band);
            let full = std::mem::replace(&mut self.pending, rest);
            self.send(&full);
        }
    }

    fn native(&mut self, bytes: &[u8]) {
        self.flush();
        self.out.extend_from_slice(bytes);
    }
}

/// A number as the two little-endian bytes ESC/POS takes (`xL xH`).
fn le(n: usize) -> [u8; 2] {
    [(n & 0xff) as u8, ((n >> 8) & 0xff) as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checkerboard(width: usize, height: usize) -> Strip {
        let mut strip = Strip::new(width, height);
        for y in 0..height {
            for x in (y % 2..width).step_by(2) {
                strip.fill(x, y, 1, 1);
            }
        }
        strip
    }

    #[test]
    fn a_column_band_is_whole_stripes_between_its_line_spacing() {
        let mut writer = BandWriter::new(GraphicCommand::Column, 16);
        writer.rows(&checkerboard(16, 30));
        let bytes = writer.finish();
        let body = bytes.strip_prefix(&RESET).unwrap();
        assert_eq!(&body[..3], &[0x1b, 0x33, 24], "ESC 3 24 first");
        assert_eq!(&body[body.len() - 2..], &[0x1b, 0x32], "ESC 2 last");
        let stripe = 5 + 16 * 3 + 1;
        assert_eq!(
            body.len(),
            3 + 2 * stripe + 2,
            "30 rows are two 24-dot stripes, the last padded"
        );
        assert_eq!(
            &body[3..8],
            &[0x1b, 0x2a, 33, 16, 0],
            "ESC * 33 and the width in dots"
        );
        assert_eq!(
            &body[8..11],
            &[0xAA, 0xAA, 0xAA],
            "column 0: dots on the even rows"
        );
        let second = 3 + stripe;
        assert_eq!(
            &body[second + 5..second + 8],
            &[0xA8, 0x00, 0x00],
            "rows 24..30, then blank"
        );
    }
}
