//! What the hub knows about one printer, and so how its paper is drawn: the roll's width, text in
//! the printer's own font or an image drawn here, and which command and character table it speaks.
//!
//! It is optional on the wire: a hub or a web client that predates it sends none, and the paper
//! stays the one every printer already prints (32 columns, cp437, no reset).

use serde::{Deserialize, Serialize};

/// The hub's shape, in camelCase. Unknown fields are ignored; an unknown value of a known field is
/// refused with the field and the value it got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintProfile {
    pub paper_width: PaperWidth,
    pub print_mode: PrintMode,
    pub graphic_command: GraphicCommand,
    pub encoding: Encoding,
    /// The `n` of `ESC t n`; `None` leaves the printer on the table it is set to.
    #[serde(default)]
    pub code_table: Option<u8>,
    pub auto_cut: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "u16", into = "u16")]
pub enum PaperWidth {
    Mm58,
    Mm80,
}

impl TryFrom<u16> for PaperWidth {
    type Error = String;

    fn try_from(mm: u16) -> std::result::Result<Self, Self::Error> {
        match mm {
            58 => Ok(Self::Mm58),
            80 => Ok(Self::Mm80),
            other => Err(format!("a paper width is 58 or 80 mm, not {other}")),
        }
    }
}

impl From<PaperWidth> for u16 {
    fn from(width: PaperWidth) -> u16 {
        match width {
            PaperWidth::Mm58 => 58,
            PaperWidth::Mm80 => 80,
        }
    }
}

impl PaperWidth {
    /// Columns of the printer's font A (12 dots a character) across the printable width.
    pub fn columns(self) -> usize {
        self.dots() / super::graphic::CELL_WIDTH_DOTS
    }

    /// The printable width at 203 dpi: 48 mm on a 58 mm roll, 72 mm on an 80 mm one.
    pub fn dots(self) -> usize {
        match self {
            Self::Mm58 => 384,
            Self::Mm80 => 576,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PrintMode {
    /// The whole paper drawn here as an image: every character prints, whatever the printer has.
    Graphic,
    /// Text in the printer's own font, through its character table.
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GraphicCommand {
    /// `GS v 0`.
    Raster,
    /// `GS ( L`, store and print.
    Graphics,
    /// `ESC *`, 24-dot columns.
    Column,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Encoding {
    Cp437,
    Cp850,
    Cp852,
    Cp858,
    Cp1252,
    Utf8,
}

impl PrintProfile {
    /// The profile as `erplora_print` receives it: absent or `null` is no profile.
    pub fn from_json(value: Option<serde_json::Value>) -> crate::Result<Option<Self>> {
        match value {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(value) => serde_json::from_value(value)
                .map(Some)
                .map_err(|e| crate::PeripheralError::InvalidPayload(format!("print profile: {e}"))),
        }
    }
}

/// The name a value has on the wire (`graphic`, `cp858`), which is also how the diagnostic ticket
/// writes it.
pub(super) fn wire_name<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name,
        Ok(other) => other.to_string(),
        Err(e) => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hub_profile() -> serde_json::Value {
        json!({
            "paperWidth": 80,
            "printMode": "text",
            "graphicCommand": "raster",
            "encoding": "cp858",
            "codeTable": 19,
            "autoCut": true,
        })
    }

    #[test]
    fn the_hubs_profile_is_read_in_camel_case() {
        let profile = PrintProfile::from_json(Some(hub_profile()))
            .unwrap()
            .unwrap();
        assert_eq!(
            profile,
            PrintProfile {
                paper_width: PaperWidth::Mm80,
                print_mode: PrintMode::Text,
                graphic_command: GraphicCommand::Raster,
                encoding: Encoding::Cp858,
                code_table: Some(19),
                auto_cut: true,
            }
        );
    }

    #[test]
    fn no_profile_and_a_null_profile_are_the_same_answer() {
        assert_eq!(PrintProfile::from_json(None).unwrap(), None);
        assert_eq!(
            PrintProfile::from_json(Some(serde_json::Value::Null)).unwrap(),
            None
        );
    }

    #[test]
    fn a_null_code_table_selects_no_table() {
        let mut value = hub_profile();
        value["codeTable"] = serde_json::Value::Null;
        let profile = PrintProfile::from_json(Some(value)).unwrap().unwrap();
        assert_eq!(profile.code_table, None);
    }

    #[test]
    fn a_field_this_app_does_not_know_is_ignored() {
        let mut value = hub_profile();
        value["dotsPerLine"] = json!(512);
        assert!(PrintProfile::from_json(Some(value)).unwrap().is_some());
    }

    #[test]
    fn an_unknown_value_is_refused_naming_it() {
        for (field, value, named) in [
            ("printMode", json!("pdf"), "pdf"),
            ("graphicCommand", json!("bitmap"), "bitmap"),
            ("encoding", json!("latin9"), "latin9"),
            ("paperWidth", json!(110), "110"),
        ] {
            let mut profile = hub_profile();
            profile[field] = value;
            let err = PrintProfile::from_json(Some(profile)).expect_err(field);
            assert_eq!(err.code(), "invalid_payload", "{field}");
            assert!(err.to_string().contains(named), "{field}: {err}");
        }
    }

    #[test]
    fn the_roll_decides_columns_and_dots() {
        assert_eq!(
            (PaperWidth::Mm58.columns(), PaperWidth::Mm58.dots()),
            (32, 384)
        );
        assert_eq!(
            (PaperWidth::Mm80.columns(), PaperWidth::Mm80.dots()),
            (48, 576)
        );
    }

    #[test]
    fn a_value_is_written_with_its_wire_name() {
        assert_eq!(wire_name(&Encoding::Cp1252), "cp1252");
        assert_eq!(wire_name(&GraphicCommand::Column), "column");
        assert_eq!(wire_name(&PrintMode::Graphic), "graphic");
        assert_eq!(wire_name(&PaperWidth::Mm58), "58");
    }
}
