//! Reusable POS hardware logic: renders **ESC/POS** and delivers it over the transport the
//! `printer_id` names.
//!
//! The crate has no UI and no server of its own. The installable app calls it in-process through
//! `invoke`, so there is no local port and no pairing token.
//!
//! **Three transports**, all fed by the same renderer — only the way the bytes leave changes:
//!   - `network:{ip}:{port}` — ESC/POS over TCP, usually on port 9100. The only one with a queue
//!     and retries (`queue`).
//!   - `bluetooth:{mac}` — SPP, **Android only**: the shell hands the rendered bytes to the Kotlin
//!     transport. There is no module here: the transport lives in the plugin.
//!   - `usb:{queue}` — the OS RAW print queue, **desktop only** (`usb`). It is not a driver of
//!     ours: it is `lp -o raw`, and the manufacturer supplies the driver. That is what makes USB
//!     supportable without writing one driver per OS.
//!
//! An HID barcode scanner is handled by the OS or the browser as a keyboard, which is why there is
//! no `scanner` or `keyboard` module.
//!
//! Retrying is the job of `queue` alone: a second retry policy elsewhere would be one nobody
//! maintains.

pub mod discovery;
pub mod drawer;
pub mod escpos;
pub mod print_target;
pub mod protocol;
pub mod queue;
pub mod registry;
pub mod usb;

#[cfg(test)]
mod test_support;

/// The standard network port for raw ESC/POS printing.
pub const ESCPOS_NETWORK_PORT: u16 = 9100;

#[derive(Debug, thiserror::Error)]
pub enum PeripheralError {
    #[error("invalid printer id: {0}")]
    InvalidPrinterId(String),
    /// Nothing reached the printer: sending the job again cannot print it twice.
    #[error("printer unreachable: {0}")]
    Unreachable(String),
    /// Part of the job reached the printer before the connection failed: whether the paper came out
    /// is unknown, so the job is not sent again on its own.
    #[error("print outcome unknown: {0}")]
    OutcomeUnknown(String),
    #[error("unknown document type: {0}")]
    UnknownDocumentType(String),
    #[error("invalid payload: {0}")]
    InvalidPayload(String),
    /// The system does not let the app on the local network: no printer there can be asked.
    #[error("local network permission denied: {0}")]
    LocalNetworkPermissionDenied(String),
    /// The device could not join the network a printer broadcasts out of the box: not in range,
    /// not at its factory settings, or the person said no to joining it.
    #[error("printer network unavailable: {0}")]
    PrinterNetworkUnavailable(String),
    /// The printer did not answer on its own network, or did not take the settings it was sent.
    #[error("printer settings not saved: {0}")]
    SettingsNotSaved(String),
    /// A device answered on the printer's network, but not as the printers the app sets up do.
    #[error("printer not supported: {0}")]
    PrinterNotSupported(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl PeripheralError {
    /// The stable word a screen branches on: screens match codes, never prose. The message is for
    /// the log; this is what survives the trip through `invoke` to a module that has to say, in the
    /// user's language, which of two opposite things went wrong — a typo in the address, or a
    /// printer that did not answer.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidPrinterId(_) => "invalid_printer_address",
            Self::Unreachable(_) => "printer_unreachable",
            Self::OutcomeUnknown(_) => "print_outcome_unknown",
            Self::UnknownDocumentType(_) => "unknown_document_type",
            Self::InvalidPayload(_) => "invalid_payload",
            Self::LocalNetworkPermissionDenied(_) => discovery::LOCAL_NETWORK_PERMISSION_DENIED,
            Self::PrinterNetworkUnavailable(_) => "printer_network_unavailable",
            Self::SettingsNotSaved(_) => "printer_settings_not_saved",
            Self::PrinterNotSupported(_) => "printer_not_supported",
            Self::Io(_) => "io_error",
            Self::Json(_) => "invalid_payload",
        }
    }
}

pub type Result<T> = std::result::Result<T, PeripheralError>;
