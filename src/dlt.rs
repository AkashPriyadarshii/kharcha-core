//! Layer 0 DLT Sender-ID Gate for Indian TRAI DLT SMS headers.
//!
//! TRAI DLT headers follow `<2-char-entity>-<6-char-header>-<1-char-category>`
//! (e.g. `AD-HDFCBK-S`, `VM-MYNTRA-P`, `JD-ZOMATO-T`).
//! Category suffixes:
//! - `-P`: Promotional (always non-transactional)
//! - `-G`: Government / informational
//! - `-S`: Service (implicit/explicit — may contain bank alerts)
//! - `-T`: Transactional

use aho_corasick::AhoCorasick;
use std::sync::LazyLock;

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

/// Verified Indian & global bank/UPI DLT sender codes (grounded in `pennywiseai-tracker`).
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

static BANK_AC: LazyLock<AhoCorasick> = LazyLock::new(|| {
    AhoCorasick::builder()
        .ascii_case_insensitive(true)
        .build(KNOWN_BANK_CODES)
        .expect("static bank codes must compile")
});

/// Returns `true` if `sender` contains a known Indian or global bank/UPI DLT code
/// (either bare like `HDFCBK` or DLT-wrapped like `AD-HDFCBK-S`, `VM-AXISBK-T`).
pub fn is_known_bank_sender(sender: &str) -> bool {
    let s = sender.trim();
    if s.is_empty() {
        return false;
    }
    BANK_AC.is_match(s)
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
