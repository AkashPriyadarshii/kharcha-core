//! Layer 0 DLT Sender-ID Gate for Indian TRAI DLT SMS headers.
//!
//! TRAI DLT headers follow `<2-char-entity>-<6-char-header>-<1-char-category>`
//! (e.g. `AD-HDFCBK-S`, `VM-MYNTRA-P`, `JD-ZOMATO-T`).
//! Category suffixes:
//! - `-P`: Promotional (always non-transactional)
//! - `-G`: Government / informational
//! - `-S`: Service (implicit/explicit — may contain bank alerts)
//! - `-T`: Transactional

/// Returns `true` if `sender` is a TRAI DLT promotional (`-P`) header that
/// should be dropped at Layer 0 before running heavy regexes.
///
/// TRAI DLT suffixes `-T` (Transactional), `-S` (Service), and `-G` (Government)
/// are allowed through Layer 0 so legitimate bank, UPI, and DBT/tax-refund
/// alerts reach the parser.
pub fn is_promotional_sender(sender: &str) -> bool {
    let s = sender.trim();
    if s.len() < 4 {
        return false;
    }
    let bytes = s.as_bytes();
    let len = bytes.len();
    if bytes[len - 2] != b'-' {
        return false;
    }
    bytes[len - 1].eq_ignore_ascii_case(&b'P')
}

/// Verified Indian & global bank/UPI DLT sender codes.
const KNOWN_BANK_CODES: &[&str] = &[
    // Indian banks & payment banks
    "AIRBNK",
    "AUBANK",
    "AXISB",
    "AXISBK",
    "BANDHAN",
    "BARODA",
    "BOBTXN",
    "BOIBNK",
    "BOIIND",
    "CANARA",
    "CANBNK",
    "CBOI",
    "CBSSBI",
    "CENTBK",
    "CITIBK",
    "CUBANK",
    "CUBLTD",
    "DBSBNK",
    "DHANBK",
    "DHANLAXMI",
    "DOPBNK",
    "EQUITA",
    "EQUITS",
    "EQUTAS",
    "FEDBNK",
    "FEDSCP",
    "FEDSMS",
    "FINOPB",
    "HDFCB",
    "HDFCBANK",
    "HDFCBK",
    "HDFCMF",
    "HSBCIN",
    "ICICI",
    "ICICIB",
    "IDBI",
    "IDBIBK",
    "IDFC",
    "IDFCBK",
    "IDFCFB",
    "INDBNK",
    "INDIANBANK",
    "INDIANBK",
    "INDUSB",
    "INDUSIND",
    "IOBCHN",
    "JANABK",
    "JANASFB",
    "JIOBNK",
    "JIOPAY",
    "JIOPBS",
    "JKBANK",
    "JKBANKL",
    "JKBNK",
    "KARBANK",
    "KBLBNK",
    "KELBNK",
    "KERALAGR",
    "KGBANK",
    "KOTAK",
    "KOTAKB",
    "KTKBANK",
    "MANJUSHREE",
    "NSDLPB",
    "PAYTMB",
    "PNBBNK",
    "PNBSMS",
    "PUNBN",
    "RBLBNK",
    "SAMPATHTXN",
    "SAMPCCTXN",
    "SARASWAT",
    "SARASWATBANK",
    "SARBNK",
    "SBIINB",
    "SBIUPI",
    "SCBANK",
    "SIBBANK",
    "SIBSMS",
    "SLCBNK",
    "SLCEIT",
    "SLICEIT",
    "SSFBNK",
    "STANCHART",
    "SURYODAY",
    "SVCB",
    "TMBANK",
    "UBOI",
    "UCOBANK",
    "UCOBNK",
    "UJJIVN",
    "UNIONB",
    "UTKARSH",
    "UTKSFB",
    "UTKSPR",
    "YESBANK",
    "YESBNK",
    // Indian UPI & fintech apps
    "AMZPAY",
    "APAY",
    "BHIMUP",
    "CRED",
    "CREDIN",
    "CSHFRE",
    "FREECH",
    "GPAYIN",
    "JUPITR",
    "JUSPAY",
    "LAZYPAY",
    "LZYPAY",
    "MOBIKW",
    "NAVI",
    "NIYOIN",
    "ONECAR",
    "ONECARD",
    "ONECRD",
    "PAYTM",
    "PHONEP",
    "PHONEPE",
    "PHONPE",
    "PLUXEE",
    "RAZORP",
    "SLICE",
    "SLICEI",
    // Global banks & cards
    "ACCESSBANK",
    "ADCB",
    "ADFAB",
    "ALAHLI",
    "ALAHLY",
    "ALECU",
    "ALINMA",
    "ALRAJHI",
    "AMEX",
    "AMEXIN",
    "ARABBANK",
    "AWASHBANK",
    "BANGKOKBANK",
    "BANKETIHAD",
    "BANKMELLAT",
    "BANKMELLI",
    "BANKMUSCAT",
    "BANQUEMISR",
    "BARCLY",
    "BKASH",
    "BKMUSCAT",
    "BRACBANK",
    "BRACBNK",
    "CHASE",
    "CHASEUK",
    "CIMB",
    "CIMBTHAI",
    "CITIBANK",
    "CITYBANK",
    "COMBANK",
    "D360BANK",
    "DASHENBANK",
    "DISCOVER",
    "DISCOVERCARD",
    "DOHABANK",
    "DUBAIFIRST",
    "EMIRATESNB",
    "EMIRATESNBD",
    "ENBD",
    "EVERESTBANK",
    "FABBANK",
    "FAYSAL",
    "GREATERBANK",
    "GREATERBNK",
    "GTBANK",
    "HUNTINGTON",
    "IFICBANK",
    "KASIKORNBANK",
    "KBANK",
    "KEYSTONE",
    "KRUNGSRI",
    "KRUNGTHAI",
    "MASHREQNEO",
    "MELLATBANK",
    "MELLIBANK",
    "MONIEPOINT",
    "MONZO",
    "MPESA",
    "NABILBANK",
    "NAVYFED",
    "NAVYFEDERAL",
    "NMBBANK",
    "PARSIANBANK",
    "PASARGAD",
    "PERSIANBANK",
    "PRIORBANK",
    "PROMERICA",
    "PSBANK",
    "REVOLT",
    "SAFWABANK",
    "SCHWAB",
    "SELCOMPESA",
    "SIKETBANK",
    "SPARKASSE",
    "STANCHARTBD",
    "STCBANK",
    "STCPAY",
    "STDBANK",
    "TBANK",
    "TIGOPESA",
    "TINKOFF",
    "TRADING212",
    "UOBTHAILAND",
    "ZAMZAMBANK",
    "ZEMENBANK",
    "ZENITH",
];

/// Returns `true` if `sender` is a known Indian or global bank/UPI DLT code:
/// bare (`HDFCBK`) or DLT-wrapped (`AD-HDFCBK-S`, `VM-AXISBK-T`). The sender
/// core must match a registered code exactly — a sender merely containing a
/// bank code as a substring does not claim that bank's identity.
pub fn is_known_bank_sender(sender: &str) -> bool {
    let s = sender.trim();
    if s.is_empty() {
        return false;
    }
    let core = dlt_core(s);
    KNOWN_BANK_CODES
        .iter()
        .any(|code| code.eq_ignore_ascii_case(core))
}

/// Sender core of a DLT header: the middle segment of
/// `<entity>-<header>-<category>`; for two-part shapes, whichever part is a
/// registered code (`<entity>-<code>` or `<code>-<category>`); else the
/// whole (bare) sender.
fn dlt_core(s: &str) -> &str {
    let parts: Vec<&str> = s.split('-').filter(|p| !p.is_empty()).collect();
    match parts.len() {
        0 => s,
        1 => parts[0],
        2 => {
            if KNOWN_BANK_CODES
                .iter()
                .any(|c| c.eq_ignore_ascii_case(parts[0]))
            {
                parts[0]
            } else {
                parts[1]
            }
        }
        _ => parts[1],
    }
}

/// Sender trust class for booking authority:
/// - `"bank"`: exact known bank/UPI sender core (see `is_known_bank_sender`).
/// - `"commercial"`: any other alphabetic sender (DLT `-T`/`-S`/`-G` headers,
///   app package names). May parse through the generic path; the caller
///   decides booking vs suggestion.
/// - `"untrusted"`: promo (`-P`) headers, personal-number senders (a person,
///   not a service), purely numeric senders, and empty senders. Must never
///   auto-book.
///
/// Enforced at booking in `engine::parse` (v1.0.7 C3): a non-blank
/// `"untrusted"` sender never books (outcome routes it to
/// `financial_unparsed`); bank/commercial — and a blank/absent sender,
/// which keeps existing-parser parity — book per existing rules. This
/// function's signature/return set is unchanged.
pub fn sender_trust_class(sender: &str) -> &'static str {
    let s = sender.trim();
    if s.is_empty() || is_promotional_sender(s) {
        return "untrusted";
    }
    if is_known_bank_sender(s) {
        return "bank";
    }
    if !s.chars().any(|c| c.is_ascii_alphabetic()) {
        return "untrusted";
    }
    "commercial"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_promotional_dlt_headers() {
        assert!(is_promotional_sender("AD-MYNTRA-P"));
        assert!(is_promotional_sender("vm-zomato-p"));
        assert!(is_promotional_sender("XY-BRAND-P"));
        assert!(is_promotional_sender(" xy-brand-p "));
    }

    #[test]
    fn allows_transactional_service_govt_and_app_senders() {
        assert!(!is_promotional_sender("AD-HDFCBK-S"));
        assert!(!is_promotional_sender("VM-AXISBK-T"));
        assert!(!is_promotional_sender("XY-BRAND-T"));
        assert!(!is_promotional_sender("XY-BRAND-G"));
        assert!(!is_promotional_sender("JD-GOVTIN-G"));
        assert!(!is_promotional_sender("HDFCBK"));
        assert!(!is_promotional_sender(
            "com.google.android.apps.nbu.paisa.user"
        ));
        assert!(!is_promotional_sender(""));
        assert!(!is_promotional_sender("-P"));
    }

    #[test]
    fn recognizes_indian_and_global_bank_senders() {
        assert!(is_known_bank_sender("AD-HDFCBK-S"));
        assert!(is_known_bank_sender("VM-ICICIB-T"));
        assert!(is_known_bank_sender("JD-SBIUPI-S"));
        assert!(is_known_bank_sender("KOTAKB"));
        assert!(is_known_bank_sender("AX-AMEXIN-S"));
        assert!(is_known_bank_sender("CHASE"));
        assert!(is_known_bank_sender("EMIRATESNBD"));
        assert!(!is_known_bank_sender("AD-MYNTRA-P"));
        assert!(!is_known_bank_sender(""));
    }
}
