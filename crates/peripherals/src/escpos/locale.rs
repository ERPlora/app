//! The paper's language.

use icu_properties::props::{GeneralCategory, GeneralCategoryGroup};
use icu_properties::CodePointMapData;

/// Which key of the catalogue below; the values live in [`Locale::label`].
///
/// An enum rather than free strings so the compiler, not a reviewer, is what guarantees every
/// label has both columns filled in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(test, derive(strum::EnumIter))]
pub(super) enum Label {
    // Ticket / invoice.
    VatNumber,
    Phone,
    Ticket,
    Date,
    Cashier,
    Customer,
    Subtotal,
    Tax,
    Discount,
    Total,
    Change,
    Thanks,
    Duplicate,
    // The full invoice.
    InvoiceTitle,
    RectifyingInvoiceTitle,
    InvoiceNumber,
    BreakdownRate,
    BreakdownBase,
    BreakdownTax,
    // The bill taken to the table.
    BillTitle,
    TableOrCustomer,
    BillNotice,
    // The kitchen chit.
    KitchenTitle,
    Table,
    Waiter,
    Round,
    Time,
    Rush,
    // The delivery note.
    DeliveryNoteTitle,
    Number,
    Address,
    Signature,
    // The cash-up report: neutral, partial (X) and closing (Z) titles.
    CashReportTitle,
    PartialReportTitle,
    CashClosingTitle,
    Session,
    Opening,
    Closing,
    // Anything else.
    GenericTitle,
    // The test sheet: the outcome, and the printer as the Hub's list of printers shows it.
    TestPageOk,
    PrinterConnection,
    PrinterAddress,
    ConnectionNetwork,
    ConnectionUsb,
    ConnectionBluetooth,
    // The diagnostic ticket: the test sheet of a printer with a profile.
    CurrencySymbols,
    Spanish,
    Romanian,
    MissingFromTable,
    Normal,
    Bold,
    DoubleHeight,
    DoubleWidth,
    Width,
    Columns,
    Dots,
    Mode,
    Command,
    Encoding,
    CodeTable,
    AutoCut,
    ModeGraphic,
    ModeText,
    CommandRaster,
    CommandGraphics,
    CommandColumn,
    Yes,
    No,
    NoTable,
    // The encoding probe.
    EncodingProbeTitle,
}

/// **The language the paper is printed in.**
///
/// The chit and the ticket are precisely the surface the CUSTOMER and the KITCHEN read, not an
/// admin screen, so a hub running in another language must not paint a translated KDS on screen
/// and push a *Spanish* chit out of the thermal printer.
///
/// **The catalogue lives here, and the language travels in the document** (`locale`). The
/// alternative — each producer sending its ~30 labels already translated inside `data` — spreads
/// one catalogue over N module repos, turns adding a label into an N-repo change, and buys a
/// half-Spanish ticket from every module that forgets one. Odoo does it this way too: the report
/// gets a `lang` and the template's own catalogue resolves the strings.
///
/// 🔴 **English is the source and `es` is a translation**, but the FALLBACK is `es`: a document
/// without `locale` prints the Spanish paper, labels and numbers alike. The device contract grows;
/// it never moves under a fleet that cannot be updated as fast as a module can.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Locale {
    En,
    #[default]
    Es,
}

impl Locale {
    /// Reads `locale` off the document.
    ///
    /// A language this printer does not carry falls back to the paper of today rather than
    /// refusing the job or printing an empty label: paper that does not come out loses a service,
    /// and a chit in the wrong language still gets the burger cooked. The region is dropped —
    /// `es-ES` and `en_GB` are the language before the separator.
    pub(super) fn from_document(data: &serde_json::Value) -> Self {
        match data
            .get("locale")
            .and_then(|v| v.as_str())
            .map(|s| {
                s.split(['-', '_'])
                    .next()
                    .unwrap_or_default()
                    .to_ascii_lowercase()
            })
            .as_deref()
        {
            Some("en") => Locale::En,
            _ => Locale::default(),
        }
    }

    /// A number the paper writes itself (an amount, a quantity, a VAT rate), formatted with a
    /// decimal point and without grouping, rewritten with the language's decimal mark: «10,00» in
    /// Spanish, as the business's screen writes it.
    pub(super) fn decimal(self, number: String) -> String {
        match self {
            Locale::En => number,
            Locale::Es => number.replace('.', ","),
        }
    }

    /// An amount with its currency symbol, where CLDR's standard currency pattern of the language
    /// puts it: `#,##0.00 ¤` in Spanish («26,50 €»), `¤#,##0.00` in English («€26.50»), the minus
    /// ahead of both. CLDR's currency spacing keeps a symbol that ends in anything but a symbol
    /// or a space apart from the digits («CHF 26.50»); its no-break space is a plain one on paper.
    pub(super) fn money(self, number: String, symbol: &str) -> String {
        let number = self.decimal(number);
        match self {
            Locale::Es => format!("{number} {symbol}"),
            Locale::En => {
                let (sign, digits) = match number.strip_prefix('-') {
                    Some(digits) => ("-", digits),
                    None => ("", number.as_str()),
                };
                let gap = if symbol.chars().last().is_some_and(touches_digits) { "" } else { " " };
                format!("{sign}{symbol}{gap}{digits}")
            }
        }
    }

    /// The catalogue, one `(en, es)` pair per key.
    ///
    /// The `es` column is, literal for literal, the Spanish paper every venue already prints — the
    /// characterisation test holds it there, because moving one of these strings moves the paper
    /// in every kitchen of the fleet at once.
    pub(super) fn label(self, key: Label) -> &'static str {
        let (en, es) = match key {
            Label::VatNumber => ("VAT: ", "NIF: "),
            Label::Phone => ("Tel: ", "Tel: "),
            // «Tique», the word the Hub's screen uses and the RAE's for the fiscal paper.
            Label::Ticket => ("Ticket: ", "Tique: "),
            Label::Date => ("Date: ", "Fecha: "),
            Label::Cashier => ("Cashier: ", "Cajero: "),
            Label::Customer => ("Customer: ", "Cliente: "),
            Label::Subtotal => ("Subtotal", "Subtotal"),
            Label::Tax => ("VAT", "IVA"),
            Label::Discount => ("Discount", "Descuento"),
            Label::Total => ("TOTAL", "TOTAL"),
            Label::Change => ("Change", "Cambio"),
            Label::Thanks => ("Thank you for your purchase", "Gracias por su compra"),
            // RD 1619/2012 art. 14.4: every copy after the original says «duplicado».
            Label::Duplicate => ("DUPLICATE", "DUPLICADO"),
            Label::InvoiceTitle => ("INVOICE", "FACTURA"),
            // What the A4 invoice, Holded, Odoo and Business Central title an R1–R4.
            Label::RectifyingInvoiceTitle => ("CORRECTIVE INVOICE", "FACTURA RECTIFICATIVA"),
            Label::InvoiceNumber => ("Invoice: ", "Factura: "),
            // The three columns of the VAT breakdown; «Cuota» is what a Spanish invoice calls the
            // tax amount of a rate.
            Label::BreakdownRate => ("Rate", "Tipo"),
            Label::BreakdownBase => ("Base", "Base"),
            Label::BreakdownTax => ("Tax", "Cuota"),
            Label::BillTitle => ("BILL", "CUENTA"),
            Label::TableOrCustomer => ("Table/Customer: ", "Mesa/Cliente: "),
            // The notice is what keeps this paper from passing for an invoice, so it has a
            // default (a producer that forgets it must not print something that looks fiscal) —
            // and the default has to be in the customer's language too.
            Label::BillNotice => (
                "Bill - not an invoice. The fiscal receipt is handed over on payment.",
                "Cuenta - no es una factura. El tique fiscal se entrega al cobrar.",
            ),
            Label::KitchenTitle => ("KITCHEN", "COCINA"),
            Label::Table => ("Table: ", "Mesa: "),
            Label::Waiter => ("Waiter: ", "Camarero: "),
            Label::Round => ("Round", "Ronda"),
            Label::Time => ("Time: ", "Hora: "),
            // «RUSH» is what an English-speaking kitchen has printed on its chits for decades;
            // a literal «URGENT» is a translation of the word, not of the paper.
            Label::Rush => ("!! RUSH !!", "!! URGENTE !!"),
            Label::DeliveryNoteTitle => ("DELIVERY NOTE", "ALBARÁN"),
            Label::Number => ("No: ", "N: "),
            Label::Address => ("Addr: ", "Dir: "),
            Label::Signature => ("Signature: ___________", "Firma: _______________"),
            // A report that says neither X nor Z may be an open session's: never «CIERRE».
            Label::CashReportTitle => ("CASH REPORT", "INFORME DE CAJA"),
            // The X and the Z as the Hub's screen titles them («Partial report (X)», «Cash
            // closing (Z)»), so the paper and the browser print never disagree.
            Label::PartialReportTitle => ("PARTIAL REPORT (X)", "INFORME PARCIAL (X)"),
            Label::CashClosingTitle => ("CASH CLOSING (Z)", "CIERRE DE CAJA (Z)"),
            Label::Session => ("Session: ", "Sesión: "),
            Label::Opening => ("Opening", "Apertura"),
            Label::Closing => ("Closing", "Cierre"),
            Label::GenericTitle => ("Document", "Documento"),
            Label::TestPageOk => ("Test Print OK", "Prueba de impresión correcta"),
            Label::PrinterConnection => ("Connection: ", "Conexión: "),
            Label::PrinterAddress => ("Address: ", "Dirección: "),
            Label::ConnectionNetwork => ("Network", "Red"),
            Label::ConnectionUsb => ("USB", "USB"),
            Label::ConnectionBluetooth => ("Bluetooth", "Bluetooth"),
            Label::CurrencySymbols => ("Currency symbols", "Símbolos de moneda"),
            Label::Spanish => ("Spanish", "Español"),
            Label::Romanian => ("Romanian", "Rumano"),
            Label::MissingFromTable => (
                "? = not in the printer's table: a ticket with it prints as an image",
                "? = no está en la tabla de la impresora: un tique con él sale como imagen",
            ),
            Label::Normal => ("Normal", "Normal"),
            Label::Bold => ("Bold", "Negrita"),
            Label::DoubleHeight => ("Double height", "Doble alto"),
            Label::DoubleWidth => ("Double width", "Doble ancho"),
            Label::Width => ("Width: ", "Ancho: "),
            Label::Columns => ("columns", "columnas"),
            Label::Dots => ("dots", "puntos"),
            // The profile in the words of the Hub's printer form, so the paper and the form agree.
            Label::Mode => ("Print mode: ", "Modo de impresión: "),
            Label::Command => ("Graphic command: ", "Orden gráfica: "),
            Label::Encoding => ("Character set: ", "Juego de caracteres: "),
            Label::CodeTable => ("Code table: ", "Tabla de caracteres: "),
            Label::AutoCut => ("Automatic cut: ", "Corte automático: "),
            Label::ModeGraphic => ("Graphic", "Gráfico"),
            Label::ModeText => ("Text", "Texto"),
            Label::CommandRaster => ("Raster (GS v 0)", "Raster (GS v 0)"),
            Label::CommandGraphics => ("Graphics (GS ( L)", "Gráficos (GS ( L)"),
            Label::CommandColumn => ("Column (ESC *)", "Columnas (ESC *)"),
            Label::Yes => ("yes", "sí"),
            Label::No => ("no", "no"),
            Label::NoTable => ("none", "ninguna"),
            // It prints before any table is chosen, so both columns are plain ASCII: the Spanish
            // is worded to need no accent and no «¿».
            Label::EncodingProbeTitle => (
                "Which line shows the euro right?",
                "Busca el euro bien impreso",
            ),
        };
        match self {
            Locale::En => en,
            Locale::Es => es,
        }
    }
}

/// Whether a symbol ending in `c` may touch the digits: CLDR's `[[:^S:]&[:^Z:]]` is what does not.
fn touches_digits(c: char) -> bool {
    let category = CodePointMapData::<GeneralCategory>::new().get(c);
    GeneralCategoryGroup::Symbol.contains(category)
        || GeneralCategoryGroup::Separator.contains(category)
}
