//! The encoding probe: one lettered line per code page the hub proposes, each in its own table.
use super::text_mode::profile;
use super::*;

const PRINTER: &str = "network:192.168.1.50:9100";

/// `ESC a 0`, `ESC E 0`, `GS ! 0`: left, not bold, normal size.
const NORMAL: [u8; 9] = [0x1b, 0x61, 0, 0x1b, 0x45, 0, 0x1d, 0x21, 0];
/// The same, bold: the title.
const BOLD: [u8; 9] = [0x1b, 0x61, 0, 0x1b, 0x45, 1, 0x1d, 0x21, 0];
/// The same, double width and height: the label.
const LARGE: [u8; 9] = [0x1b, 0x61, 0, 0x1b, 0x45, 0, 0x1d, 0x21, 0x30];

fn probe(candidates: serde_json::Value) -> serde_json::Value {
    json!({ "business_name": "Bar Manolo", "locale": "en", "encoding_probe": candidates })
}

fn two_candidates() -> serde_json::Value {
    probe(json!([
        { "label": "A", "encoding": "cp858", "code_table": 19 },
        { "label": "B", "encoding": "cp1252", "code_table": 16 },
    ]))
}

fn text_80() -> PrintProfile {
    profile(PrintMode::Text, Encoding::Cp858, Some(19), PaperWidth::Mm80)
}

/// The bytes of one probe line: its label large, then the sample at normal size.
fn line(label: u8, sample: &[u8]) -> Vec<u8> {
    [&LARGE[..], &[label], &NORMAL, b"  ", sample, b"\n"].concat()
}

fn printed(data: &serde_json::Value, profile: Option<&PrintProfile>) -> Printed {
    render_test_page_with(PRINTER, data, profile).expect("a probe")
}

#[test]
fn each_candidate_prints_its_line_in_its_own_table() {
    let expected = [
        &[0x1b, 0x40, 0x1c, 0x2e][..],
        &BOLD,
        b"Which line shows the euro right?\n",
        &[0x1b, 0x74, 19],
        &line(b'A', &[0xD5, b' ', 0xA0, b' ', 0xA4]),
        &[0x1b, 0x74, 16],
        &line(b'B', &[0x80, b' ', 0xE1, b' ', 0xF1]),
        &[0x1b, 0x74, 0],
        b"\n\n\n",
        &[0x1d, 0x56, 0x01],
    ]
    .concat();
    let printed = printed(&two_candidates(), Some(&text_80()));
    assert_eq!(printed.path, PaperPath::Text);
    assert_eq!(printed.bytes, expected);
}

#[test]
fn the_probe_replaces_the_diagnostic_ticket_in_any_print_mode() {
    let text = printed(&two_candidates(), Some(&text_80())).bytes;
    let mut graphic = text_80();
    graphic.print_mode = PrintMode::Graphic;
    let probe = printed(&two_candidates(), Some(&graphic));
    assert_eq!(probe.path, PaperPath::Text, "always the printer's own text");
    assert_eq!(probe.bytes, text);
    assert!(
        !text.windows(5).any(|w| w == b"cp858"),
        "none of the diagnostic ticket's profile lines"
    );
    assert!(
        !text.windows(2).any(|w| w == [0x1b, 0x70]),
        "no ESC p, no drawer kick"
    );
}

#[test]
fn without_auto_cut_the_probe_feeds_but_is_not_cut() {
    let mut no_cut = text_80();
    no_cut.auto_cut = false;
    let bytes = printed(&two_candidates(), Some(&no_cut)).bytes;
    assert!(bytes.ends_with(&[0x1b, 0x74, 0, b'\n', b'\n', b'\n']));
}

#[test]
fn a_printer_without_a_profile_prints_the_probe_and_cuts() {
    let bytes = printed(&two_candidates(), None).bytes;
    assert_eq!(bytes, printed(&two_candidates(), Some(&text_80())).bytes);
}

#[test]
fn the_title_is_in_the_documents_language_and_plain_ascii() {
    let mut data = two_candidates();
    data["locale"] = json!("es");
    let bytes = printed(&data, Some(&text_80())).bytes;
    let title = b"En que linea sale bien el euro?\n";
    assert!(bytes.windows(title.len()).any(|w| w == title));
}

#[test]
fn a_utf8_candidate_starts_its_line_as_a_utf8_job_does_and_the_next_one_cancels_again() {
    let data = probe(json!([
        { "label": "A", "encoding": "cp858", "code_table": 19 },
        { "label": "E", "encoding": "utf8", "code_table": null },
        { "label": "B", "encoding": "cp1252", "code_table": 16 },
    ]));
    let bytes = printed(&data, Some(&text_80())).bytes;
    let utf8_then_cp1252 = [
        &[0x1b, 0x40][..],
        &line(b'E', "€ á ñ".as_bytes()),
        &[0x1c, 0x2e, 0x1b, 0x74, 16],
        &line(b'B', &[0x80, b' ', 0xE1, b' ', 0xF1]),
    ]
    .concat();
    assert!(
        bytes
            .windows(utf8_then_cp1252.len())
            .any(|w| w == utf8_then_cp1252),
        "{bytes:02x?}"
    );
}

#[test]
fn a_table_without_the_euro_writes_eur_and_leaves_out_a_letter_it_lacks() {
    let data = probe(json!([
        { "label": "C", "encoding": "cp437", "code_table": 0 },
        { "label": "D", "encoding": "cp852", "code_table": null },
    ]));
    let bytes = printed(&data, Some(&text_80())).bytes;
    for expected in [line(b'C', b"EUR \xA0 \xA4"), line(b'D', b"EUR \xA0")] {
        assert!(
            bytes.windows(expected.len()).any(|w| w == expected),
            "{bytes:02x?}"
        );
    }
    assert_eq!(
        bytes.iter().filter(|&&b| b == b'?').count(),
        1,
        "only the title's own question mark"
    );
}

#[test]
fn a_probe_the_app_cannot_print_is_refused() {
    let candidate = json!({ "label": "A", "encoding": "cp858", "code_table": 19 });
    for (probe_value, named) in [
        (
            json!([{ "label": "A", "encoding": "latin9", "code_table": 1 }]),
            "latin9",
        ),
        (json!(vec![candidate.clone(); 13]), "12"),
        (json!([]), "empty"),
        (json!("cp858"), "encoding probe"),
        (
            json!([{ "label": "A", "encoding": "cp858", "code_table": 300 }]),
            "300",
        ),
    ] {
        for profile in [Some(text_80()), None] {
            let err = render_test_page_with(PRINTER, &probe(probe_value.clone()), profile.as_ref())
                .expect_err(named);
            assert_eq!(err.code(), "invalid_payload", "{named}");
            assert!(err.to_string().contains(named), "{named}: {err}");
        }
    }
    let twelve = probe(json!(vec![candidate; 12]));
    assert!(
        render_test_page_with(PRINTER, &twelve, None).is_ok(),
        "12 fit"
    );
}

#[test]
fn a_null_probe_is_no_probe() {
    let data = json!({ "encoding_probe": null });
    assert_eq!(
        mask_clock(&render_test_page_with(PRINTER, &data, None).unwrap().bytes),
        mask_clock(&render_test_page(PRINTER, &data))
    );
    let diagnostic = render_test_page_with(PRINTER, &data, Some(&text_80())).unwrap();
    assert!(
        diagnostic.bytes.windows(5).any(|w| w == b"cp858"),
        "the diagnostic ticket, naming its profile"
    );
}
