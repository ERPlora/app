use super::charset;
use super::graphic::Strip;
use super::locale::Locale;
use super::profile::{PrintMode, PrintProfile};
use super::{FISCAL_QR_SIDE_DOTS, LINE_WIDTH, QR_MODULE_DOTS};
use icu_normalizer::{ComposingNormalizerBorrowed, DecomposingNormalizerBorrowed};
use oem_cp::Cp437;
use qrcode::{EcLevel, QrCode};

/// Horizontal alignment (`ESC a n`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// The print state `set` selects: alignment, bold, double height and double width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Style {
    pub(super) align: Align,
    pub(super) bold: bool,
    pub(super) double_h: bool,
    pub(super) double_w: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self { align: Align::Left, bold: false, double_h: false, double_w: false }
    }
}

/// One step of the paper, in the order a renderer writes it. The text is already in the form the
/// paper prints it, so every sink draws the same characters the layout was measured with.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Op {
    Style(Style),
    Text(String),
    Barcode(String),
    Qr { data: String, module_dots: u8 },
    /// A picture already in dots, centred across the roll; only the paper drawn as an image has it.
    Logo(Strip),
    Cut,
}

/// Records what a renderer puts on the paper; the paper's sink ([`super::paper`]) turns it into
/// bytes. Without a profile it is the paper every printer already prints: 32 columns in cp437.
pub struct EscposBuilder {
    ops: Vec<Op>,
    /// Decimals every amount is printed with: the scale of the document's currency.
    decimals: usize,
    /// The paper's language, which writes the decimal mark of every amount.
    locale: Locale,
    /// The symbol every amount carries, placed by [`Self::locale`]; without one, the bare number.
    currency: Option<String>,
    profile: Option<PrintProfile>,
}

impl Default for EscposBuilder {
    fn default() -> Self {
        Self {
            ops: Vec::new(),
            decimals: DEFAULT_MONEY_DECIMALS,
            locale: Locale::default(),
            currency: None,
            profile: None,
        }
    }
}

/// The scale a document without `decimals` is printed in: the euro's.
const DEFAULT_MONEY_DECIMALS: usize = 2;

/// The widest scale ISO 4217 defines (CLF, UYW). A document asking for more is not trusted.
const MAX_MONEY_DECIMALS: u64 = 4;

/// The longest `currency_symbol` the paper prints («CHF», «lei»); a longer one is not a symbol.
const MAX_CURRENCY_SYMBOL_CHARS: usize = 5;

/// The longest code `GS k` takes (its length is one byte) once the CODE128 prefix is added.
const MAX_BARCODE_LEN: usize = 250;

/// The most a QR symbol command carries (`GS ( k` fn 180).
const MAX_QR_BYTES: usize = 7080;

/// The whole number of dots a module takes so the symbol of `data` is the nearest to `side_dots`.
/// Data no QR can carry keeps [`QR_MODULE_DOTS`]: the printer refuses it on its own, and the image
/// refuses it with an error.
fn module_dots_for_side(data: &str, side_dots: usize) -> u8 {
    let Ok(code) = QrCode::with_error_correction_level(data.as_bytes(), EcLevel::M) else {
        return QR_MODULE_DOTS;
    };
    let modules = code.width();
    u8::try_from((side_dots + modules / 2) / modules).unwrap_or(QR_MODULE_DOTS)
}

/// The currency scale a document declares in `decimals`: JPY 0, EUR 2, KWD 3.
///
/// The amounts reach the paper as major-unit floats that the producer (`sales`) already divided by
/// that scale, so the paper only needs to know how many digits to show. Anything that is not a
/// whole number in `0..=4` falls back to two decimals — what a document without the field prints —
/// rather than printing a ticket with nine.
pub(super) fn money_decimals(data: &serde_json::Value) -> usize {
    data.get("decimals")
        .and_then(|v| v.as_u64())
        .filter(|d| *d <= MAX_MONEY_DECIMALS)
        .map_or(DEFAULT_MONEY_DECIMALS, |d| d as usize)
}

/// The symbol a document declares in `currency_symbol`. One that is not a string, is empty or is
/// longer than [`MAX_CURRENCY_SYMBOL_CHARS`] is ignored rather than refused: a ticket from an older
/// or odd producer prints with bare amounts, as it did before the field existed.
pub(super) fn currency_symbol(data: &serde_json::Value) -> Option<String> {
    data.get("currency_symbol")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty() && s.chars().count() <= MAX_CURRENCY_SYMBOL_CHARS)
        .map(str::to_string)
}

impl EscposBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// The paper of a printer with this profile; `None` is the paper without one.
    pub(super) fn for_paper(profile: Option<PrintProfile>) -> Self {
        Self { profile, ..Self::default() }
    }

    /// Prints every amount with `decimals` digits (the currency's scale).
    pub fn with_money_decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self
    }

    /// Writes every amount with the decimal mark of `locale`.
    pub(super) fn with_locale(mut self, locale: Locale) -> Self {
        self.locale = locale;
        self
    }

    /// Prints every amount with `symbol`, placed the way the paper's language writes money.
    pub(super) fn with_currency_symbol(mut self, symbol: Option<String>) -> Self {
        self.currency = symbol;
        self
    }

    pub(super) fn profile(&self) -> Option<&PrintProfile> {
        self.profile.as_ref()
    }

    /// Columns of the printer's normal font across the roll.
    pub(super) fn columns(&self) -> usize {
        self.profile.map_or(LINE_WIDTH, |p| p.paper_width.columns())
    }

    /// An amount as the paper shows it, in the currency's scale and the paper's language: `1500`
    /// in yen, `1.234` in dinars on English paper; with a symbol, `12,50 €` in Spanish and
    /// `€12.50` in English.
    pub fn money(&self, amount: f64) -> String {
        let number = format!("{amount:.prec$}", prec = self.decimals);
        match &self.currency {
            Some(symbol) => self.locale.money(number, symbol),
            None => self.locale.decimal(number),
        }
    }

    /// Print state: alignment + bold + double height/width (`ESC a`, `ESC E`, `GS !`).
    pub fn set(&mut self, align: Align, bold: bool, double_h: bool, double_w: bool) -> &mut Self {
        self.ops.push(Op::Style(Style { align, bold, double_h, double_w }));
        self
    }

    /// Text, in the form the paper prints it ([`Self::printable`]).
    pub fn text(&mut self, txt: &str) -> &mut Self {
        let printable = self.printable(txt);
        self.ops.push(Op::Text(printable));
        self
    }

    /// A rule of `mark` across the whole roll.
    pub(super) fn rule(&mut self, mark: char) -> &mut Self {
        self.text(&format!("{}\n", mark.to_string().repeat(self.columns())))
    }

    /// Feeds the paper out and cuts it (`\n\n\n` + `GS V 1`); a profile without auto-cut only feeds.
    pub fn cut(&mut self) -> &mut Self {
        self.ops.push(Op::Cut);
        self
    }

    /// **Native** barcode (`GS k`): 12-13 digits are an EAN13, anything else a CODE128 with what is
    /// not printable ASCII as `?`. An empty code, or one over the command's limit, prints as the
    /// text `[code]` so no invalid bytes are sent.
    pub fn barcode(&mut self, code: &str) -> &mut Self {
        if code.is_empty() || code.len() > MAX_BARCODE_LEN {
            return self.text(&format!("[{code}]\n"));
        }
        self.ops.push(Op::Barcode(code.to_string()));
        self
    }

    /// QR code, model 2, error correction M, with modules of [`QR_MODULE_DOTS`]. Empty data, or
    /// data over the command's limit (~7 KB), prints nothing.
    pub fn qr(&mut self, data: &str) -> &mut Self {
        self.qr_sized(data, QR_MODULE_DOTS)
    }

    /// The VeriFactu QR: its module is chosen so the symbol measures [`FISCAL_QR_SIDE_DOTS`]
    /// whatever the length of the link. A longer link needs more modules, and with a fixed module
    /// a long series number would take it past 40 mm and off the 58 mm roll.
    pub fn fiscal_qr(&mut self, data: &str) -> &mut Self {
        self.qr_of_side(data, FISCAL_QR_SIDE_DOTS)
    }

    /// [`Self::qr_sized`] with the module that makes the symbol the nearest to `side_dots`.
    pub(super) fn qr_of_side(&mut self, data: &str, side_dots: usize) -> &mut Self {
        self.qr_sized(data, module_dots_for_side(data, side_dots))
    }

    /// [`Self::qr`] with its module size in dots: a secondary code prints smaller so the one the
    /// paper is for stays the one the eye goes to.
    pub fn qr_sized(&mut self, data: &str, module_dots: u8) -> &mut Self {
        if !data.is_empty() && data.len() <= MAX_QR_BYTES {
            self.ops.push(Op::Qr { data: data.to_string(), module_dots });
        }
        self
    }

    pub(super) fn logo(&mut self, logo: Strip) -> &mut Self {
        self.ops.push(Op::Logo(logo));
        self
    }

    /// Right-aligned total line: `Label        12.50`. A label that leaves no room for its amount
    /// wraps by words and the amount stays on its first line, so the printer never folds a line
    /// through the amount; a single word wider than that room takes the amount to a line of its own.
    pub fn total_line(&mut self, label: &str, amount: f64) -> &mut Self {
        let amount = self.money(amount);
        let room = self.columns().saturating_sub(self.printed_columns(&amount) + 1);
        if self.printed_columns(label) <= room {
            return self.amount_line(label, &amount);
        }
        let lines = self.wrap(label, room);
        match lines.split_first() {
            Some((first, rest)) if first.chars().count() <= room => {
                self.amount_line(first, &amount);
                for line in rest {
                    self.text(&format!("{line}\n"));
                }
            }
            _ => {
                for line in &lines {
                    self.text(&format!("{line}\n"));
                }
                self.amount_line("", &amount);
            }
        }
        self
    }

    fn amount_line(&mut self, label: &str, amount: &str) -> &mut Self {
        // Without a profile or a symbol the padding counts UTF-8 bytes, as it always did: that
        // paper must not move by one column, even where an accented label leaves its amount one short.
        let used = match (self.profile, &self.currency) {
            (None, None) => label.len() + amount.len(),
            _ => self.printed_columns(label) + self.printed_columns(amount),
        };
        let padding = self.columns().saturating_sub(used).max(1);
        self.text(&format!("{label}{}{amount}\n", " ".repeat(padding)))
    }

    /// `txt` right-aligned in a column `width` columns wide, measured as the paper prints it.
    pub(super) fn pad_start(&self, txt: &str, width: usize) -> String {
        format!("{}{txt}", " ".repeat(width.saturating_sub(self.printed_columns(txt))))
    }

    /// Columns `txt` takes on the paper. Without a profile, its characters as written.
    pub(super) fn columns_of(&self, txt: &str) -> usize {
        match self.profile {
            None => txt.chars().count(),
            Some(_) => self.printed_columns(txt),
        }
    }

    /// Columns `txt` takes once printed, with or without a profile: where `€` prints as `EUR`, three.
    fn printed_columns(&self, txt: &str) -> usize {
        self.printable(txt).chars().count()
    }

    /// The text as this paper prints it: [`to_printable`] without a profile; with one, typography
    /// made plain and the euro kept wherever the paper can print it.
    pub(super) fn printable(&self, txt: &str) -> String {
        match self.profile {
            None => to_printable(txt),
            Some(profile) => {
                let euro_prints = profile.print_mode == PrintMode::Graphic
                    || charset::has_euro(profile.encoding);
                charset::normalize(txt, euro_prints)
            }
        }
    }

    /// Splits a text into lines of at most `width` columns, **by words**.
    ///
    /// The printer cuts by column without looking where: without this, the bill's notice would come
    /// out split in the middle of a word. A word longer than the width is left as it is — splitting
    /// it would make it unreadable, and it is better for the printer to fold it. It measures the
    /// text as it reaches the paper: where `€` prints as `EUR`, that is three columns.
    pub(super) fn wrap(&self, txt: &str, width: usize) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let mut current = String::new();
        for word in self.printable(txt).split_whitespace() {
            if current.is_empty() {
                current.push_str(word);
            } else if current.chars().count() + 1 + word.chars().count() <= width {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(std::mem::take(&mut current));
                current.push_str(word);
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
        lines
    }

    /// What the paper holds, for its sink.
    pub(super) fn into_ops(self) -> Vec<Op> {
        self.ops
    }

    /// The bytes of the paper without a profile.
    pub fn finish(self) -> Vec<u8> {
        super::native::legacy_bytes(&self.ops)
    }
}

/// **Typographic punctuation and accented letters → what a cp437 printer can actually produce.**
/// The paper without a profile.
///
/// The encoder replaces whatever cp437 cannot represent with `?`, so the translated bill notice
/// («Cuenta — no es una factura», with the em dash a translator naturally types) would reach the
/// paper as «Cuenta ? no es una factura». Curly quotes, ellipses and non-breaking spaces do the
/// same, and they come from people writing in a text editor — not a habit anybody is going to stop
/// having, so this is the layer that copes.
///
/// cp437 has á é í ó ú ñ Ñ É Ü but not Á Í Ó Ú (nor À, Ã, Ê, õ…): a letter it lacks prints without
/// its accent, «CRUSTÁCEOS» as «CRUSTACEOS», rather than as «CRUST?CEOS». An accent that arrives as
/// a separate combining character is first joined to its letter, so it prints the same.
pub(super) fn to_printable(txt: &str) -> String {
    let mut out = String::with_capacity(txt.len());
    for c in ComposingNormalizerBorrowed::new_nfc().normalize_iter(txt.chars()) {
        // A control character a customer could type into a note is a printer command, not text.
        if charset::is_droppable_control(c) {
            continue;
        }
        if let Some(plain) = charset::plain_typography(c) {
            out.push_str(plain);
            continue;
        }
        match c {
            // cp437 predates the euro. A footer saying `EUR` beats one saying `?`.
            '\u{20AC}' => out.push_str("EUR"),
            // Only letters lose their accent: «≠» is «=» plus a stroke, and must not print as «=».
            other if other.is_alphabetic() && Cp437::try_from(other).is_err() => {
                push_without_accent(&mut out, other);
            }
            other => out.push(other),
        }
    }
    out
}

/// What has no printable letter inside (a symbol, an ideogram) is left for the encoder's `?`.
fn push_without_accent(out: &mut String, c: char) {
    let base: String = DecomposingNormalizerBorrowed::new_nfd()
        .normalize_iter(std::iter::once(c))
        .filter(|part| Cp437::try_from(*part).is_ok())
        .collect();
    if base.is_empty() {
        out.push(c);
    } else {
        out.push_str(&base);
    }
}

/// A line read at a glance from a step away (the table on a chit or on its QR card): bold, double
/// height and, when it fits, double width. A line the printer would split in two in double width
/// keeps double height only.
pub(super) fn print_headline(b: &mut EscposBuilder, align: Align, txt: &str) {
    let wide = b.columns_of(txt) * 2 <= b.columns();
    b.set(align, true, true, wide);
    b.text(&format!("{txt}\n"));
}

/// Prints prose the business or the producer writes (a header, a footer, an address, a note)
/// wrapped by words to the paper, keeping the line breaks it already has.
///
/// Printed as one line, the printer folds it at its own column count without looking where, and
/// the customer gets words cut in two on a 58 mm roll and on an 80 mm one alike.
pub(super) fn print_wrapped(b: &mut EscposBuilder, txt: &str) {
    for own_line in txt.lines() {
        let wrapped = b.wrap(own_line, b.columns());
        if wrapped.is_empty() {
            b.text("\n");
        }
        for line in wrapped {
            b.text(&format!("{line}\n"));
        }
    }
}

/// Prints the note somebody typed for an article, after its `mark` and without emphasis, wrapped by
/// words and keeping its line breaks. Its other lines are indented as far as the first: at the
/// margin they would read as one more article.
pub(super) fn print_note(b: &mut EscposBuilder, mark: &str, note: &str) {
    let width = b.columns() - mark.len();
    let lines: Vec<String> = note.lines().flat_map(|own_line| b.wrap(own_line, width)).collect();
    let Some((first, rest)) = lines.split_first() else {
        return;
    };
    b.set(Align::Left, false, false, false);
    b.text(&format!("{mark}{first}\n"));
    let indent = " ".repeat(mark.len());
    for line in rest {
        b.text(&format!("{indent}{line}\n"));
    }
}
