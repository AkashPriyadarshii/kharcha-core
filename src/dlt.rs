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
    "ATMSBI",
    "AUBANK",
    "AXISB",
    "AXISBK",
    "BANDHAN",
    "BARODA",
    "BOBSMS",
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
    "SBIBNK",
    "SBIINB",
    "SBIOTP",
    "SBIUPI",
    "SBYONO",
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

/// Typed sender trust classification for v0.4 callers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SenderTrust {
    Bank,
    Commercial,
    Untrusted,
}

/// Typed wrapper around `sender_trust_class`.
pub fn sender_trust_class_v2(sender: &str) -> SenderTrust {
    match sender_trust_class(sender) {
        "bank" => SenderTrust::Bank,
        "commercial" => SenderTrust::Commercial,
        _ => SenderTrust::Untrusted,
    }
}

/// Source category for an Android notification package name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum NotificationSource {
    Upi,
    Bank,
    Card,
    Wallet,
    Ecommerce,
}

/// Maps known Android payment/bank/ecommerce package names to a source class.
pub fn notification_source(package: &str) -> Option<NotificationSource> {
    let p = package.trim().to_ascii_lowercase();
    match p.as_str() {
        "com.google.android.apps.nbu.paisa.user"
        | "com.phonepe.app"
        | "net.one97.paytm"
        | "in.org.npci.upiapp"
        | "in.amazon.mshop.android.shopping.pay"
        | "com.naviapp"
        | "com.whatsapp" => Some(NotificationSource::Upi),
        "com.snapwork.hdfc"
        | "com.csam.icici.bank.imobile"
        | "com.sbi.lotusintouch"
        | "com.axis.mobile"
        | "com.msf.kbank.mobile"
        | "com.idfcfirstbank.optimus"
        | "com.bob.mobilebanking"
        | "com.jupiter.app" => Some(NotificationSource::Bank),
        "com.dreamplug.androidapp" | "com.onecard.app" | "indwin.c3.shareapp" => {
            Some(NotificationSource::Card)
        }
        "com.mobikwik_new" | "com.freecharge.android" => Some(NotificationSource::Wallet),
        "in.amazon.mshop.android.shopping"
        | "com.flipkart.android"
        | "com.application.zomato"
        | "in.swiggy.android"
        | "com.ubercab" => Some(NotificationSource::Ecommerce),
        _ => None,
    }
}

/// Normalizes a DLT sender header or app package name to a canonical uppercase
/// lookup key.
///
/// Strips an optional 2-char alphanumeric TRAI DLT operator/circle prefix
/// (`AD-`, `VM-`, `JX-`, etc.) and an optional trailing DLT category suffix
/// (`-S`, `-T`, `-P`, `-G`), trims whitespace, and uppercases. Bare senders and
/// app package names are left intact (trimmed and uppercased).
pub fn canonical_sender_key(sender: &str) -> String {
    let mut s = sender.trim();
    let bytes = s.as_bytes();
    if bytes.len() > 3
        && bytes[2] == b'-'
        && bytes[0].is_ascii_alphanumeric()
        && bytes[1].is_ascii_alphanumeric()
    {
        s = &s[3..];
    }
    let bytes = s.as_bytes();
    if bytes.len() > 2
        && bytes[bytes.len() - 2] == b'-'
        && matches!(
            bytes[bytes.len() - 1].to_ascii_uppercase(),
            b'S' | b'T' | b'P' | b'G'
        )
    {
        s = &s[..bytes.len() - 2];
    }
    s.to_ascii_uppercase()
}

/// Lightweight OTP check using keyword matching (no second regex engine).
pub fn contains_otp(text: &str) -> bool {
    let lc = text.to_ascii_lowercase();
    lc.contains("otp")
        || lc.contains("one time password")
        || lc.contains("one-time password")
        || lc.contains("verification code")
        || lc.contains("do not share")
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
        assert!(is_known_bank_sender("JX-BOBSMS-S"));
        assert!(is_known_bank_sender("AD-ATMSBI-S"));
        assert!(is_known_bank_sender("AD-SBYONO-S"));
        assert!(is_known_bank_sender("AX-SBIOTP-S"));
        assert!(is_known_bank_sender("KOTAKB"));
        assert!(is_known_bank_sender("AX-AMEXIN-S"));
        assert!(is_known_bank_sender("CHASE"));
        assert!(is_known_bank_sender("EMIRATESNBD"));
        assert!(!is_known_bank_sender("AD-MYNTRA-P"));
        assert!(!is_known_bank_sender(""));
    }

    #[test]
    fn canonicalizes_dlt_and_bare_senders() {
        assert_eq!(canonical_sender_key("AD-HDFCBK-S"), "HDFCBK");
        assert_eq!(canonical_sender_key("VM-HDFCBK-T"), "HDFCBK");
        assert_eq!(canonical_sender_key("  jx-hdfcbk-p "), "HDFCBK");
        assert_eq!(canonical_sender_key("JD-GOVTIN-G"), "GOVTIN");
        assert_eq!(canonical_sender_key("HDFCBK"), "HDFCBK");
        assert_eq!(canonical_sender_key(" hdfcbk "), "HDFCBK");
        assert_eq!(canonical_sender_key("AD-HDFCBK"), "HDFCBK");
        assert_eq!(canonical_sender_key("HDFCBK-S"), "HDFCBK");
        assert_eq!(
            canonical_sender_key("com.google.android.apps.nbu.paisa.user"),
            "COM.GOOGLE.ANDROID.APPS.NBU.PAISA.USER"
        );
        assert_eq!(canonical_sender_key("AD-FOO-X"), "FOO-X");
        assert_eq!(canonical_sender_key("   "), "");
        assert_eq!(canonical_sender_key(""), "");
        assert_eq!(canonical_sender_key("AD-"), "AD-");
    }
}
