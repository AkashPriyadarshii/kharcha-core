//! Standalone SMS parser for international banks, mobile-money rails,
//! and global card issuers across Americas, Europe, MENA, South Asia,
//! Southeast Asia, and Africa.
//!
//! Pure, deterministic, panic-free (`LazyLock<Regex>` only) dispatch keyed by
//! canonical SMS sender ID (or TRAI-style DLT header).

use std::sync::LazyLock;

use regex::Regex;

use crate::dlt::is_promotional_sender;
use crate::money::parse_amount_paise;
use crate::non_transaction::{ASCII_CI, is_non_transaction};
use crate::parser::{MAX_INPUT_BYTES, ParsedPayment};

macro_rules! static_re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(&format!("{ASCII_CI}{})", $pat)).expect("static global bank regex")
        });
    };
}

/// Canonical `(sender_code, display_name)` table covering international banks,
/// mobile-money operators, and card issuers across 6 regions.
const GLOBAL_BANK_SENDERS: &[(&str, &str)] = &[
    // --- Americas ---
    ("CHASE", "Chase"),
    ("JPMCHASE", "Chase"),
    ("CHASEBANK", "Chase"),
    ("CHASEUS", "Chase"),
    ("CHASEUK", "Chase UK"),
    ("SCHWAB", "Charles Schwab"),
    ("CHARLESSCHWAB", "Charles Schwab"),
    ("CSCHWAB", "Charles Schwab"),
    ("CITI", "Citi"),
    ("CITIBANK", "Citi"),
    ("CITICARD", "Citi"),
    ("CITICRD", "Citi"),
    ("CITIUSA", "Citi"),
    ("CITIBK", "Citi"),
    ("DISCOVER", "Discover"),
    ("DISCOVERCARD", "Discover"),
    ("DISCOVERBK", "Discover"),
    ("HUNTINGTON", "Huntington"),
    ("HUNTBANK", "Huntington"),
    ("HNBUS", "Huntington"),
    ("NAVYFED", "Navy Federal"),
    ("NAVYFEDERAL", "Navy Federal"),
    ("NFCU", "Navy Federal"),
    ("ADELFI", "AdelFi"),
    ("ADELFICU", "AdelFi"),
    ("ALTANA", "Altana FCU"),
    ("ALTANAFCU", "Altana FCU"),
    ("ALECU", "Altana FCU"),
    ("CITIZENS", "Citizens Bank"),
    ("CITIZENSBK", "Citizens Bank"),
    ("CITIZENSBANK", "Citizens Bank"),
    ("OLDHICKORY", "Old Hickory"),
    ("OHCU", "Old Hickory"),
    ("BANCOLOMBIA", "Bancolombia"),
    ("BANCOL", "Bancolombia"),
    ("BCOLOMBIA", "Bancolombia"),
    ("BANCOAGRICOLA", "Banco Agricola"),
    ("BCOAGRICOLA", "Banco Agricola"),
    ("AGRICOLA", "Banco Agricola"),
    ("CUSCATLAN", "Banco Cuscatlan"),
    ("BANCOCUSCATLAN", "Banco Cuscatlan"),
    ("BCOCUSCATLAN", "Banco Cuscatlan"),
    ("PROMERICA", "Banco Promerica"),
    ("BANCOPROMERICA", "Banco Promerica"),
    ("BCOPROMERICA", "Banco Promerica"),
    // --- Europe ---
    ("MONZO", "Monzo"),
    ("MONZOBANK", "Monzo"),
    ("MONZOUK", "Monzo"),
    ("REVOLUT", "Revolut"),
    ("REVOLT", "Revolut"),
    ("REVLT", "Revolut"),
    ("TRADING212", "Trading 212"),
    ("T212", "Trading 212"),
    ("SPARKASSE", "Sparkasse Rhein-Maas"),
    ("SPKRHEINMAAS", "Sparkasse Rhein-Maas"),
    ("SPKRM", "Sparkasse Rhein-Maas"),
    ("SPARKASSERM", "Sparkasse Rhein-Maas"),
    ("FINECO", "Fineco"),
    ("FINECOBANK", "Fineco"),
    ("BPCE", "BPCE"),
    ("CAISSEEPARGNE", "BPCE"),
    ("BANQUEPOPULAIRE", "BPCE"),
    ("ENPARA", "Enpara"),
    ("ENPARACOM", "Enpara"),
    ("MILLENNIUM", "Millennium BCP"),
    ("MILLENNIUMBCP", "Millennium BCP"),
    ("MILLENNIUMBIM", "Millennium BCP"),
    ("BCP", "Millennium BCP"),
    ("BIM", "Millennium BCP"),
    ("MBANK", "mBank CZ"),
    ("MBANKCZ", "mBank CZ"),
    ("PRIORBANK", "Priorbank"),
    ("PRIOR", "Priorbank"),
    ("BELARUSBANK", "Belarusbank"),
    ("BELBANK", "Belarusbank"),
    ("ASBBELARUS", "Belarusbank"),
    ("TBANK", "T-Bank"),
    ("TINKOFF", "T-Bank"),
    ("TINKOFFBANK", "T-Bank"),
    // --- Middle East / MENA ---
    ("EMIRATESNBD", "Emirates NBD"),
    ("EMIRATESNB", "Emirates NBD"),
    ("ENBD", "Emirates NBD"),
    ("EMIRATESISLAMIC", "Emirates Islamic"),
    ("EMIRATESISL", "Emirates Islamic"),
    ("EIB", "Emirates Islamic"),
    ("ADCB", "ADCB"),
    ("ADCBAE", "ADCB"),
    ("FAB", "FAB"),
    ("FABBANK", "FAB"),
    ("FIRSTABUDHABI", "FAB"),
    ("ADFAB", "FAB"),
    ("MASHREQ", "Mashreq"),
    ("MASHREQBANK", "Mashreq"),
    ("MASHREQNEO", "Mashreq"),
    ("MASHREQEG", "Mashreq Egypt"),
    ("MASHREQEGYPT", "Mashreq Egypt"),
    ("DUBAIFIRST", "Dubai First"),
    ("DXBFIRST", "Dubai First"),
    ("LIV", "Liv Bank"),
    ("LIVBANK", "Liv Bank"),
    ("LIVME", "Liv Bank"),
    ("DOHABANK", "Doha Bank"),
    ("DOHABK", "Doha Bank"),
    ("QNB", "QNB"),
    ("QNBALAHLI", "QNB"),
    ("QATARNTL", "QNB"),
    ("BANKMUSCAT", "Bank Muscat"),
    ("BKMUSCAT", "Bank Muscat"),
    ("BMUSCAT", "Bank Muscat"),
    ("BANKETIHAD", "Bank Al Etihad"),
    ("ALETIHAD", "Bank Al Etihad"),
    ("ETIHADBANK", "Bank Al Etihad"),
    ("BANKALETIHAD", "Bank Al Etihad"),
    ("ARABBANK", "Arab Bank"),
    ("ARABBK", "Arab Bank"),
    ("IIAB", "Islamic International Arab Bank"),
    ("IIABANK", "Islamic International Arab Bank"),
    ("ISLAMICARAB", "Islamic International Arab Bank"),
    ("JIB", "Jordan Islamic Bank"),
    ("JORDANISLAMIC", "Jordan Islamic Bank"),
    ("JIBANK", "Jordan Islamic Bank"),
    ("SAFWABANK", "Safwa Islamic Bank"),
    ("SAFWA", "Safwa Islamic Bank"),
    ("SAFWAISLAMIC", "Safwa Islamic Bank"),
    ("ORANGEMONEY", "Orange Money Jordan"),
    ("ORANGEMONEYJO", "Orange Money Jordan"),
    ("OMJO", "Orange Money Jordan"),
    ("ALRAJHI", "Al Rajhi"),
    ("ALRAJHIRMK", "Al Rajhi"),
    ("ALRAJHICRD", "Al Rajhi"),
    ("RAJHI", "Al Rajhi"),
    ("ALAHLI", "SNB Al Ahli"),
    ("SNB", "SNB Al Ahli"),
    ("SNBALAHLI", "SNB Al Ahli"),
    ("SNBKSA", "SNB Al Ahli"),
    ("NCB", "SNB Al Ahli"),
    ("ALINMA", "Alinma"),
    ("ALINMABANK", "Alinma"),
    ("D360", "D360"),
    ("D360BANK", "D360"),
    ("STCBANK", "STC Bank"),
    ("STCPAY", "STC Bank"),
    ("STC", "STC Bank"),
    ("BARQ", "Barq"),
    ("BARQAPP", "Barq"),
    ("BARQSA", "Barq"),
    ("BSF", "BSF"),
    ("FRANSI", "BSF"),
    ("BANQUESAUDI", "BSF"),
    ("BSFKSA", "BSF"),
    ("SABB", "SABB"),
    ("SAB", "SABB"),
    ("SABBBANK", "SABB"),
    ("MOBILYPAY", "Mobily Pay"),
    ("MOBILY", "Mobily Pay"),
    ("CIB", "CIB Egypt"),
    ("CIBEGYPT", "CIB Egypt"),
    ("CIBEG", "CIB Egypt"),
    ("BANQUEMISR", "Banque Misr"),
    ("BMISR", "Banque Misr"),
    ("MISR", "Banque Misr"),
    ("NBE", "National Bank of Egypt"),
    ("ALAHLY", "National Bank of Egypt"),
    ("NBEEGYPT", "National Bank of Egypt"),
    ("MELLAT", "Mellat"),
    ("BANKMELLAT", "Mellat"),
    ("MELLATBANK", "Mellat"),
    ("MELLI", "Melli"),
    ("BANKMELLI", "Melli"),
    ("MELLIBANK", "Melli"),
    ("PARSIAN", "Parsian"),
    ("PARSIANBANK", "Parsian"),
    ("PERSIANBANK", "Parsian"),
    ("PASARGAD", "Pasargad"),
    ("PASARGADBK", "Pasargad"),
    ("BPI", "Pasargad"),
    ("BANKINO", "Bankino"),
    ("BLUBANK", "BluBank"),
    ("BLU", "BluBank"),
    ("REFAH", "Refah"),
    ("REFAHBANK", "Refah"),
    // --- South Asia ---
    ("BKASH", "bKash"),
    ("BKASHBD", "bKash"),
    ("BRACBANK", "BRAC Bank"),
    ("BRACBNK", "BRAC Bank"),
    ("BRAC", "BRAC Bank"),
    ("CITYBANK", "City Bank Bangladesh"),
    ("THECITYBANK", "City Bank Bangladesh"),
    ("CITYBANKBD", "City Bank Bangladesh"),
    ("IFIC", "IFIC Bangladesh"),
    ("IFICBANK", "IFIC Bangladesh"),
    ("IFICBD", "IFIC Bangladesh"),
    ("STANCHARTBD", "Standard Chartered Bangladesh"),
    ("SCBBD", "Standard Chartered Bangladesh"),
    ("SCBD", "Standard Chartered Bangladesh"),
    ("NABIL", "Nabil Bank"),
    ("NABILBANK", "Nabil Bank"),
    ("NABIL_ALERT", "Nabil Bank"),
    ("NABILALERT", "Nabil Bank"),
    ("EVEREST", "Everest Bank"),
    ("EVERESTBANK", "Everest Bank"),
    ("EBL", "Everest Bank"),
    ("EBLNP", "Everest Bank"),
    ("EVEREST_ALERT", "Everest Bank"),
    ("NMB", "NMB Bank"),
    ("NMBBANK", "NMB Bank"),
    ("NMB_ALERT", "NMB Bank"),
    ("NMBNP", "NMB Bank"),
    ("SIDDHARTHA", "Siddhartha Bank"),
    ("SBL", "Siddhartha Bank"),
    ("SIDDHARTHABANK", "Siddhartha Bank"),
    ("SBL_ALERT", "Siddhartha Bank"),
    ("LAXMI", "Laxmi Sunrise Bank"),
    ("LAXMIBANK", "Laxmi Sunrise Bank"),
    ("LAXMISUNRISE", "Laxmi Sunrise Bank"),
    ("LSL", "Laxmi Sunrise Bank"),
    ("NEPALBANK", "Nepal Bank"),
    ("NBL", "Nepal Bank"),
    ("NBLNP", "Nepal Bank"),
    ("NEPALSBI", "Nepal SBI"),
    ("NSBL", "Nepal SBI"),
    ("NSBI", "Nepal SBI"),
    ("PRIMEBANK", "Prime Commercial Bank"),
    ("PCBL", "Prime Commercial Bank"),
    ("PRIMECBL", "Prime Commercial Bank"),
    ("PRIME_ALERT", "Prime Commercial Bank"),
    ("LUMBINI", "Lumbini Bikas Bank"),
    ("LBBL", "Lumbini Bikas Bank"),
    ("LUMBINIBIKAS", "Lumbini Bikas Bank"),
    ("MBL", "Machhapuchhre Bank"),
    ("MACHHAPUCHHRE", "Machhapuchhre Bank"),
    ("MBLNP", "Machhapuchhre Bank"),
    ("MANJUSHREE", "Manjushree Finance"),
    ("MFIL", "Manjushree Finance"),
    ("MANJUSHREEFIN", "Manjushree Finance"),
    ("SCBNP", "Standard Chartered Nepal"),
    ("STANCHARTNP", "Standard Chartered Nepal"),
    ("SCNEPAL", "Standard Chartered Nepal"),
    ("COMBANK", "Commercial Bank Sri Lanka"),
    ("COMB", "Commercial Bank Sri Lanka"),
    ("COMBANKSL", "Commercial Bank Sri Lanka"),
    ("HNB", "HNB"),
    ("HNBANK", "HNB"),
    ("HNBSL", "HNB"),
    ("NDB", "NDB"),
    ("NDBBANK", "NDB"),
    ("NDBSL", "NDB"),
    ("NTB", "Nations Trust Bank"),
    ("NATIONSTRUST", "Nations Trust Bank"),
    ("NTBSL", "Nations Trust Bank"),
    ("NSB", "NSB"),
    ("NSBSL", "NSB"),
    ("NSBANK", "NSB"),
    ("SAMPATH", "Sampath Bank"),
    ("SAMPATHBANK", "Sampath Bank"),
    ("SAMPATHTXN", "Sampath Bank"),
    ("SAMPCCTXN", "Sampath Bank"),
    // --- Southeast Asia ---
    ("KBANK", "Kasikornbank"),
    ("KASIKORNBANK", "Kasikornbank"),
    ("KASIKORN", "Kasikornbank"),
    ("KPLUS", "Kasikornbank"),
    ("BANGKOKBANK", "Bangkok Bank"),
    ("BBL", "Bangkok Bank"),
    ("BBLTH", "Bangkok Bank"),
    ("SCB", "Siam Commercial Bank"),
    ("SCBTH", "Siam Commercial Bank"),
    ("SCBTHAI", "Siam Commercial Bank"),
    ("SIAMCOMM", "Siam Commercial Bank"),
    ("SIAMCOMMERCIAL", "Siam Commercial Bank"),
    ("SCBEASY", "Siam Commercial Bank"),
    ("KRUNGSRI", "Krungsri"),
    ("BAY", "Krungsri"),
    ("KRUNGSRIBK", "Krungsri"),
    ("KRUNGTHAI", "Krung Thai Bank"),
    ("KTB", "Krung Thai Bank"),
    ("KRUNGTHAIBK", "Krung Thai Bank"),
    ("TTB", "TTB"),
    ("TTBBANK", "TTB"),
    ("TMBTHANACHART", "TTB"),
    ("UOBTHAILAND", "UOB Thailand"),
    ("UOBTH", "UOB Thailand"),
    ("UOBT", "UOB Thailand"),
    ("GSB", "GSB"),
    ("GSBTH", "GSB"),
    ("MYMO", "GSB"),
    ("BAAC", "BAAC"),
    ("BAACTH", "BAAC"),
    ("KTC", "KTC Credit Card"),
    ("KTCCARD", "KTC Credit Card"),
    ("KTCTHAI", "KTC Credit Card"),
    ("CIMB", "CIMB Thai"),
    ("CIMBTHAI", "CIMB Thai"),
    ("CIMBTH", "CIMB Thai"),
    // --- Africa ---
    ("MPESA", "M-Pesa"),
    ("M-PESA", "M-Pesa"),
    ("MPESAKE", "M-Pesa"),
    ("MPESATZ", "M-Pesa"),
    ("MPESAMZ", "M-Pesa"),
    ("TIGOPESA", "Tigo Pesa"),
    ("TIGO-PESA", "Tigo Pesa"),
    ("TIGO", "Tigo Pesa"),
    ("SELCOMPESA", "Selcom Pesa"),
    ("SELCOM", "Selcom Pesa"),
    ("MIXX", "Mixx by Yas"),
    ("MIXXBYYAS", "Mixx by Yas"),
    ("MIXXYAS", "Mixx by Yas"),
    ("YAS", "Mixx by Yas"),
    ("EMOLA", "E-Mola"),
    ("E-MOLA", "E-Mola"),
    ("ACCESSBANK", "Access Bank"),
    ("ACCESS", "Access Bank"),
    ("ACCESSNG", "Access Bank"),
    ("GTBANK", "GTBank"),
    ("GTB", "GTBank"),
    ("GTCO", "GTBank"),
    ("ZENITH", "Zenith Bank"),
    ("ZENITHBANK", "Zenith Bank"),
    ("KEYSTONE", "Keystone Bank"),
    ("KEYSTONEBK", "Keystone Bank"),
    ("MONIEPOINT", "Moniepoint"),
    ("MONIEPT", "Moniepoint"),
    ("OPAY", "OPay"),
    ("OPAYNG", "OPay"),
    ("VFD", "VFD"),
    ("VFDMFB", "VFD"),
    ("VBANK", "VFD"),
    ("JAIZ", "Jaiz Bank"),
    ("JAIZBANK", "Jaiz Bank"),
    ("SCBNG", "Standard Chartered Nigeria"),
    ("STANCHARTNG", "Standard Chartered Nigeria"),
    ("SCNIGERIA", "Standard Chartered Nigeria"),
    ("CBE", "CBE"),
    ("CBEETH", "CBE"),
    ("COMMETH", "CBE"),
    ("AWASH", "Awash Bank"),
    ("AWASHBANK", "Awash Bank"),
    ("ABYSSINIA", "Bank of Abyssinia"),
    ("BOA", "Bank of Abyssinia"),
    ("BOABANK", "Bank of Abyssinia"),
    ("DASHEN", "Dashen Bank"),
    ("DASHENBANK", "Dashen Bank"),
    ("SIKET", "Siket Bank"),
    ("SIKETBANK", "Siket Bank"),
    ("ZAMZAM", "ZamZam Bank"),
    ("ZAMZAMBANK", "ZamZam Bank"),
    ("ZEMEN", "Zemen Bank"),
    ("ZEMENBANK", "Zemen Bank"),
    ("TELEBIRR", "Telebirr"),
    ("TELEBIRR127", "Telebirr"),
    ("ETHIOTELE", "Telebirr"),
    ("EQUITY", "Equity Bank Kenya"),
    ("EQUITYBANK", "Equity Bank Kenya"),
    ("EQUITYKE", "Equity Bank Kenya"),
    ("CRDB", "CRDB"),
    ("CRDBBANK", "CRDB"),
    ("DTB", "Diamond Trust Bank"),
    ("DIAMONDTRUST", "Diamond Trust Bank"),
    ("DTBBANK", "Diamond Trust Bank"),
    ("NMBTZ", "NMB Tanzania"),
    ("NMBTANZANIA", "NMB Tanzania"),
    ("NMBPLC", "NMB Tanzania"),
    ("STDBANK", "Standard Bank Mozambique"),
    ("STANDARDBANK", "Standard Bank Mozambique"),
    ("STANBIC", "Standard Bank Mozambique"),
    ("STDBANKMZ", "Standard Bank Mozambique"),
];

// Currency tokens shared across prefix and suffix amount extractors.
const CURRENCY_TOKEN_PAT: &str = concat!(
    r"(?:US\$|S\$|C\$|A\$|NZ\$|HK\$|R\$|₹|€|£|¥|৳|₦|฿|₵|₫|₱|₽|₺|₴|\$",
    r"|\b(?:Rs|Tk|Dhs|Ksh|Tsh|USh|NRs)\.?",
    r"|\b(?:RM|USD|CAD|MXN|COP|SVC|CRC|GTQ|BRL|ARS|CLP|PEN",
    r"|EUR|GBP|CHF|CZK|PLN|TRY|BYN|RUB|SEK|NOK|DKK",
    r"|AED|SAR|QAR|OMR|JOD|KWD|BHD|EGP|IRR|IRT|ILS|LBP",
    r"|BDT|NPR|LKR|INR|PKR|THB|MYR|SGD|IDR|PHP|VND",
    r"|KES|TZS|MZN|NGN|ETB|UGX|GHS|ZAR|RWF|XOF|XAF|MAD",
    r"|JPY|AUD|NZD|HKD)\b)"
);

// Pre-mask Avl Limit / Available Limit clauses before any amount extraction
// so card credit limits never become transaction amounts.
static_re!(
    CREDIT_LIMIT_CLAUSE_RE,
    r"\b(?:avl\.?|avail\.?|available|remaining|rem\.?|total)[ \t\n\x0B\f\r]+(?:(?:credit|cr\.?)[ \t\n\x0B\f\r]+)?(?:limit|lmt)\b(?:[ \t\n\x0B\f\r]+(?:is|was|of|remaining|remains?|updated[ \t\n\x0B\f\r]+to|now))?[ \t\n\x0B\f\r:=(-]*(?:(?:US\$|S\$|C\$|A\$|₹|€|£|¥|৳|₦|฿|\$|\b(?:Rs|Tk|Dhs|Ksh|Tsh|USh|NRs)\.?|\b[A-Z]{3}\b)[ \t\n\x0B\f\r]*)?[0-9][0-9,]*(?:[.,][0-9]{1,2})?(?:[ \t\n\x0B\f\r]*(?:₹|€|£|¥|৳|₦|฿|\$|\b[A-Z]{3}\b))?"
);

// Mask balance clauses after extracting `balance_paise` so balances never leak
// into `amount_paise`.
static_re!(
    BALANCE_CLAUSE_RE,
    r"\b(?:new[ \t]+m-?pesa[ \t]+bal(?:ance)?|m-?pesa[ \t]+bal(?:ance)?|avl\.?[ \t]*bal(?:ance)?|avail(?:able)?[ \t]*bal(?:ance)?|current[ \t]+bal(?:ance)?|new[ \t]+bal(?:ance)?|closing[ \t]+bal(?:ance)?|clear[ \t]+bal(?:ance)?|ledger[ \t]+bal(?:ance)?|wallet[ \t]+bal(?:ance)?|remaining[ \t]+bal(?:ance)?|total[ \t]*bal(?:ance)?|\bbal(?:ance)?|\bsaldo)\b(?:[ \t]+(?:is|was|as[ \t]+on[ \t]+[^:.\r\n]+))?[ \t:=(-]*(?:(?:US\$|S\$|C\$|A\$|₹|€|£|¥|৳|₦|฿|\$|\b(?:Rs|Tk|Dhs|Ksh|Tsh|USh|NRs)\.?|\b[A-Z]{3}\b)[ \t]*)?[0-9][0-9,]*(?:[.,][0-9]{1,2})?(?:[ \t]*(?:₹|€|£|¥|৳|₦|฿|\$|\b[A-Z]{3}\b))?"
);

static_re!(
    BALANCE_EXTRACT_RE,
    r"\b(?:new[ \t]+m-?pesa[ \t]+bal(?:ance)?|m-?pesa[ \t]+bal(?:ance)?|avl\.?[ \t]*bal(?:ance)?|avail(?:able)?[ \t]*bal(?:ance)?|current[ \t]+bal(?:ance)?|new[ \t]+bal(?:ance)?|closing[ \t]+bal(?:ance)?|clear[ \t]+bal(?:ance)?|ledger[ \t]+bal(?:ance)?|wallet[ \t]+bal(?:ance)?|remaining[ \t]+bal(?:ance)?|total[ \t]*bal(?:ance)?|\bbal(?:ance)?|\bsaldo)\b(?:[ \t]+(?:is|was|as[ \t]+on[ \t]+[^:.\r\n]+))?[ \t:=(-]*(?:(?:US\$|S\$|C\$|A\$|₹|€|£|¥|৳|₦|฿|\$|\b(?:Rs|Tk|Dhs|Ksh|Tsh|USh|NRs)\.?|\b[A-Z]{3}\b)[ \t]*)?([0-9][0-9,]*(?:[.,][0-9]{1,2})?)"
);

static AMOUNT_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        "{ASCII_CI}{CURRENCY_TOKEN_PAT}[ \\t\\r\\n]*([0-9][0-9,]*(?:[.,][0-9]{{1,2}})?))"
    ))
    .expect("static global bank prefix amount regex")
});

static AMOUNT_SUFFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        "{ASCII_CI}\\b([0-9][0-9,]*(?:[.,][0-9]{{1,2}})?)[ \\t\\r\\n]*{CURRENCY_TOKEN_PAT})"
    ))
    .expect("static global bank suffix amount regex")
});

static_re!(
    CONTEXT_AMOUNT_RE,
    r"\b(?:debited|credited|spent|paid|withdrawn|deposited|sent|received|purchase(?:d)?|charged|deducted|loaded|cash[ \t]+out|cash[ \t]+in)(?:[ \t]+(?:by|for|with|of|amt|amount))?[ \t:=-]+([0-9][0-9,]*(?:\.[0-9]{1,2})?)\b"
);

static_re!(
    ACCOUNT_MASK_RE,
    r"(?:a/?c|acct|account|acc|ac)[ \t]*(?:no\.?|number)?[ \t]*(?:ending(?:[ \t]+(?:in|with))?)?[ \t:=-]*(?:[0-9]{0,6}[xX*•●.\-]+)?([0-9]{3,18})\b"
);

static_re!(
    CARD_MASK_RE,
    r"(?:credit[ \t]+card|debit[ \t]+card|t\.?deb|card)[ \t]*(?:no\.?|number)?[ \t]*(?:ending(?:[ \t]+(?:in|with))?)?[ \t:=-]*(?:[0-9]{0,6}[xX*•●.\-]+)?([0-9]{3,18})\b"
);

static_re!(
    REF_EXTRACT_RE,
    r"\b(?:trxid|txn[ \t]*id|transaction[ \t]*(?:id|no\.?|ref(?:erence)?)|upi[ \t]*ref(?:erence)?(?:[ \t]*no\.?)?|utr(?:[ \t]*no\.?)?|rrn|ref(?:erence)?(?:[ \t]*(?:no\.?|id))?)[ \t]*[:#\-]?[ \t]*([A-Za-z0-9]{6,32})\b"
);

static_re!(
    MPESA_CONFIRMED_REF_RE,
    r"^([A-Za-z0-9]{8,14})[ \t]+confirmed\b"
);

static_re!(
    SPEND_VERB_RE,
    r"\b(?:debited|debit[ \t]+alert|debit[ \t]+of|withdrawn|withdrawal|spent|paid|deducted|charged|purchased?|cash[ \t]+out|send[ \t]+money|sent|payment[ \t]+of|payment[ \t]+to|transferred[ \t]+to|transfer[ \t]+of|transfer[ \t]+to|dr\.?|compra|pagado|pago|retiro|enviado)\b"
);

static_re!(
    RECEIVE_VERB_RE,
    r"\b(?:credited|received|deposit(?:ed)?|refund(?:ed)?|reversed|reversal|cashback|cash[ \t]+in|direct[ \t]+deposit|transfer[ \t]+in|deposit/transfer[ \t]+in|abono|recibido|cr\.?|credit[ \t]+alert|credit[ \t]+of|credit[ \t]+to[ \t]+(?:your[ \t]+)?(?:a/?c|acct|account|wallet|card))\b"
);

static_re!(
    FAILED_OR_FUTURE_RE,
    r"\b(?:failed|declined|unsuccessful|rejected|cancelled|canceled|insufficient[ \t]+funds|not[ \t]+debited|could[ \t]+not[ \t]+be[ \t]+(?:debited|processed)|will[ \t]+be[ \t]+debited|is[ \t]+due|payment[ \t]+due|upcoming[ \t]+payment|payment[ \t]+reminder)\b"
);

// --- Merchant extraction patterns ------------------------------------------

static_re!(
    DESC_MERCHANT_RE,
    r"\bdesc(?:ription)?[ \t]*[:\-][ \t]*([^\r\n.]+)"
);

static_re!(
    MPESA_SENT_PAID_RE,
    r"\b(?:sent|paid)[ \t]+to[ \t]+([+A-Za-z0-9_.\-& ]{1,60}?)(?:[ \t]+(?:on[ \t]+[0-9]|at[ \t]+[0-9]|via\b|new[ \t]+m-?pesa|bal(?:ance)?\b|ref\b)|[ \t]*[.,]|$)"
);

static_re!(
    BKASH_CASH_OUT_SEND_RE,
    r"\b(?:cash[ \t]+out|send[ \t]+money|payment(?:[ \t]+of)?)[ \t]+(?:Tk\.?|BDT|৳)[ \t]*[0-9,]+(?:\.[0-9]{1,2})?[ \t]+to[ \t]+([+A-Za-z0-9_.\-& ]{1,60}?)(?:[ \t]+(?:is[ \t]+)?successful|[ \t]+(?:fee|bal(?:ance)?|trxid|ref)\b|[ \t]*[.,]|$)"
);

static_re!(
    CARD_AT_MERCHANT_RE,
    r"\b(?:spent|purchase(?:d)?|paid|charged|used|compra)[ \t]+.*?\b(?:at|en)[ \t]+([+A-Za-z0-9_.\-&' ]{1,60}?)(?:[ \t]+(?:(?:with|by|on|using)[ \t]+(?:your[ \t]+)?(?:(?:credit|debit)[ \t]+)?card|on[ \t]+[0-9]|via\b|for\b|avl\b|avail\b|available\b|bal(?:ance)?\b|new[ \t]+bal|ref\b|trxid\b)|[ \t]*\.(?:[ \t]+|$)|[ \t]*,|$)"
);

static_re!(
    TO_AT_MERCHANT_RE,
    r"\b(?:transferred[ \t]+to|transfer[ \t]+to|trf[ \t]+to|paid[ \t]+to|sent[ \t]+to|payment[ \t]+to|to|at)[ \t]+([+A-Za-z0-9_.\-&'@ ]{1,60}?)(?:[ \t]+(?:(?:with|by|on|using)[ \t]+(?:your[ \t]+)?(?:(?:credit|debit)[ \t]+)?card|via\b|using\b|from[ \t]+(?:a/?c|acct|account|your)|on[ \t]+[0-9]|avl\b|avail\b|available\b|bal(?:ance)?\b|new[ \t]+bal|ref\b|trxid\b|is[ \t]+successful|successful)|[ \t]*\.(?:[ \t]+|$)|[ \t]*[,;]|$)"
);

static_re!(
    FROM_MERCHANT_RE,
    r"\b(?:received[^\r\n.]{0,60}?[ \t]+from|credited[^\r\n.]{0,60}?[ \t]+from|transfer(?:[ \t]+in)?[^\r\n.]{0,60}?[ \t]+from|deposit(?:ed)?[^\r\n.]{0,60}?[ \t]+from|from|by)[ \t]+([+A-Za-z0-9_.\-&'@ ]{1,60}?)(?:[ \t]+(?:on[ \t]+[0-9]|via\b|into\b|to[ \t]+(?:a/?c|acct|account)|avl\b|avail\b|available\b|bal(?:ance)?\b|new[ \t]+bal|fee\b|ref\b|trxid\b)|[ \t]*\.(?:[ \t]+|$)|[ \t]*[,;]|$)"
);

static_re!(TRAILING_PHONE_RE, r"[ \t]+0[0-9]{8,10}$");

static_re!(
    TRAILING_NOISE_RE,
    r"[ \t]+(?:on|via|using|with|from|into|thru|through|ref|trxid|utr|rrn|is|was|successful|successfully)$"
);

static_re!(TRAILING_PUNCT_RE, r"[ \t.,:;/\-]+$");

static_re!(
    GENERIC_MERCHANT_RE,
    r"^(?:your|your[ \t]+a/?c|your[ \t]+account|a/?c|acct|account|acc|bank|card|credit[ \t]+card|debit[ \t]+card|self|unknown|merchant|wallet|payment|transfer)$"
);

fn lookup_sender_code(code: &str) -> Option<&'static str> {
    GLOBAL_BANK_SENDERS
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(code))
        .map(|(_, name)| *name)
}

/// Maps a canonical (or DLT-wrapped) international bank, mobile-money, or card
/// sender ID to its display name. Returns `None` if unrecognized.
pub fn global_bank_name(canonical_sender: &str) -> Option<&'static str> {
    let s = canonical_sender.trim();
    if s.is_empty() {
        return None;
    }
    // Check full string first so hyphenated IDs like `M-PESA` / `TIGO-PESA` /
    // `E-MOLA` match before DLT segment splitting.
    if let Some(name) = lookup_sender_code(s) {
        return Some(name);
    }
    let parts: Vec<&str> = s.split('-').filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        [first, second] => lookup_sender_code(first).or_else(|| lookup_sender_code(second)),
        [_, middle, ..] => lookup_sender_code(middle),
        _ => None,
    }
}

/// Parses an SMS alert from a supported international bank, mobile-money rail,
/// or card issuer into a [`ParsedPayment`].
///
/// Pre-masks `Avl Limit / Available Limit` clauses, filters non-transactional
/// alerts via [`crate::non_transaction::is_non_transaction`], and extracts
/// `amount_paise`, `is_income`, `account_mask`, `merchant`, `balance_paise`,
/// and `upi_ref`.
pub fn parse_global_bank_sms(canonical_sender: &str, body: &str) -> Option<ParsedPayment> {
    if body.len() > MAX_INPUT_BYTES {
        return None;
    }
    if is_promotional_sender(canonical_sender) {
        return None;
    }
    let bank = global_bank_name(canonical_sender)?;
    let trimmed = body.trim();
    if trimmed.is_empty() || is_non_transaction(trimmed) || FAILED_OR_FUTURE_RE.is_match(trimmed) {
        return None;
    }

    let balance_paise = extract_balance_paise(trimmed);
    let upi_ref = extract_ref(trimmed);

    // Pre-mask credit-limit clauses first, then balance clauses, so limits and
    // balances never leak into transaction amount extraction.
    let no_limit = CREDIT_LIMIT_CLAUSE_RE.replace_all(trimmed, " ");
    let masked = BALANCE_CLAUSE_RE.replace_all(&no_limit, " ");

    let amount_paise = extract_tx_amount_paise(&masked)?;

    let has_spend = SPEND_VERB_RE.is_match(&masked);
    let has_receive = RECEIVE_VERB_RE.is_match(&masked);
    if !has_spend && !has_receive {
        return None;
    }

    let lower_masked = masked.to_ascii_lowercase();
    let is_income = determine_is_income(&lower_masked, has_spend, has_receive);
    let account_mask = extract_mask(&masked);
    let merchant = extract_merchant(&masked, is_income);
    let payment_method = classify_payment_method(bank, &lower_masked, is_income);

    let needs_review = merchant == "Unknown" && account_mask.is_none() && balance_paise.is_none();

    Some(ParsedPayment {
        amount_paise,
        merchant,
        is_income,
        upi_ref,
        balance_paise,
        account_mask,
        bank_name: Some(bank.to_string()),
        needs_review,
        payment_method,
        note: None,
    })
}

fn determine_is_income(lower_masked: &str, has_spend: bool, has_receive: bool) -> bool {
    if !has_receive {
        return false;
    }
    if !has_spend {
        return true;
    }
    if lower_masked.contains("refund")
        || lower_masked.contains("cashback")
        || lower_masked.contains("reversed")
        || lower_masked.contains("direct deposit")
        || lower_masked.contains("payment received")
        || lower_masked.contains("you have received")
        || lower_masked.contains("cash in")
        || lower_masked.contains("credit alert")
    {
        return true;
    }
    let spend_pos = SPEND_VERB_RE.find(lower_masked).map(|m| m.start());
    let receive_pos = RECEIVE_VERB_RE.find(lower_masked).map(|m| m.start());
    match (spend_pos, receive_pos) {
        (Some(s), Some(r)) => r < s,
        (None, Some(_)) => true,
        _ => false,
    }
}

fn normalize_amount_str(raw: &str) -> String {
    let s = raw.trim().replace(' ', "");
    match (s.rfind('.'), s.rfind(',')) {
        (Some(dot_idx), Some(comma_idx)) => {
            if comma_idx > dot_idx {
                // European/LatAm format e.g. `1.250,50`
                s.replace('.', "").replace(',', ".")
            } else {
                // Standard format e.g. `1,250.50`
                s.replace(',', "")
            }
        }
        (None, Some(comma_idx)) => {
            let after_comma = &s[comma_idx + 1..];
            if s.matches(',').count() == 1 && (after_comma.len() == 1 || after_comma.len() == 2) {
                s.replace(',', ".")
            } else {
                s.replace(',', "")
            }
        }
        _ => s,
    }
}

fn parse_positive_amount(raw: &str) -> Option<i64> {
    let normalized = normalize_amount_str(raw);
    parse_amount_paise(Some(&normalized)).filter(|&v| v > 0)
}

fn extract_tx_amount_paise(masked_body: &str) -> Option<i64> {
    if let Some(caps) = AMOUNT_PREFIX_RE.captures(masked_body)
        && let Some(m) = caps.get(1)
        && let Some(paise) = parse_positive_amount(m.as_str())
    {
        return Some(paise);
    }
    if let Some(caps) = AMOUNT_SUFFIX_RE.captures(masked_body)
        && let Some(m) = caps.get(1)
        && let Some(paise) = parse_positive_amount(m.as_str())
    {
        return Some(paise);
    }
    CONTEXT_AMOUNT_RE
        .captures(masked_body)
        .and_then(|c| c.get(1))
        .and_then(|m| parse_positive_amount(m.as_str()))
}

fn extract_balance_paise(text: &str) -> Option<i64> {
    let raw = BALANCE_EXTRACT_RE.captures(text)?.get(1)?.as_str();
    parse_positive_amount(raw)
}

fn extract_mask(text: &str) -> Option<String> {
    let digits = ACCOUNT_MASK_RE
        .captures(text)
        .and_then(|c| c.get(1))
        .or_else(|| CARD_MASK_RE.captures(text).and_then(|c| c.get(1)))?
        .as_str();
    let len = digits.len();
    if len > 4 {
        Some(digits[len - 4..].to_string())
    } else {
        Some(digits.to_string())
    }
}

fn extract_ref(text: &str) -> Option<String> {
    for caps in REF_EXTRACT_RE.captures_iter(text) {
        if let Some(m) = caps.get(1) {
            let val = m.as_str();
            if val.bytes().any(|b| b.is_ascii_digit()) {
                return Some(val.to_string());
            }
        }
    }
    if let Some(caps) = MPESA_CONFIRMED_REF_RE.captures(text)
        && let Some(m) = caps.get(1)
    {
        let val = m.as_str();
        if val.bytes().any(|b| b.is_ascii_digit()) {
            return Some(val.to_string());
        }
    }
    None
}

fn extract_merchant(masked_body: &str, is_income: bool) -> String {
    if let Some(caps) = DESC_MERCHANT_RE.captures(masked_body)
        && let Some(m) = caps.get(1)
    {
        let mut raw = m.as_str().trim();
        let upper = raw.to_ascii_uppercase();
        if let Some(rest) = upper.strip_prefix("TRANSFER TO ") {
            raw = &raw[raw.len() - rest.len()..];
        } else if let Some(rest) = upper.strip_prefix("FROM ") {
            raw = &raw[raw.len() - rest.len()..];
        }
        let cleaned = clean_merchant(raw);
        if cleaned != "Unknown" {
            return cleaned;
        }
    }

    if is_income {
        if let Some(caps) = FROM_MERCHANT_RE.captures(masked_body)
            && let Some(m) = caps.get(1)
        {
            let cleaned = clean_merchant(m.as_str());
            if cleaned != "Unknown" {
                return cleaned;
            }
        }
        return "Unknown".to_string();
    }

    for re in [
        &*BKASH_CASH_OUT_SEND_RE,
        &*MPESA_SENT_PAID_RE,
        &*CARD_AT_MERCHANT_RE,
        &*TO_AT_MERCHANT_RE,
    ] {
        if let Some(caps) = re.captures(masked_body)
            && let Some(m) = caps.get(1)
        {
            let cleaned = clean_merchant(m.as_str());
            if cleaned != "Unknown" {
                return cleaned;
            }
        }
    }

    "Unknown".to_string()
}

fn clean_merchant(raw: &str) -> String {
    let mut name = raw.trim().to_string();
    // Keep standalone phone numbers (e.g. bKash `01711223344`), strip trailing
    // phone attached after a recipient name (e.g. M-Pesa `JOHN KAMAU 0712345678`).
    let stripped_phone = TRAILING_PHONE_RE.replace(&name, "").into_owned();
    if !stripped_phone.trim().is_empty() {
        name = stripped_phone;
    }

    loop {
        let no_noise = TRAILING_NOISE_RE.replace(name.trim(), "").into_owned();
        let no_punct = TRAILING_PUNCT_RE.replace(no_noise.trim(), "").into_owned();
        if no_punct == name {
            break;
        }
        name = no_punct;
    }

    let trimmed = name.trim();
    if trimmed.is_empty()
        || GENERIC_MERCHANT_RE.is_match(trimmed)
        || (trimmed.len() <= 7 && trimmed.bytes().all(|b| b.is_ascii_digit()))
    {
        return "Unknown".to_string();
    }
    trimmed.to_string()
}

fn classify_payment_method(bank: &str, lower: &str, is_income: bool) -> Option<String> {
    if lower.contains("credit card") || bank == "KTC Credit Card" || bank == "Dubai First" {
        return Some(if is_income { "CARD" } else { "CREDIT_CARD" }.to_string());
    }
    if lower.contains("debit card") || lower.contains("t.deb") {
        return Some(if is_income { "CARD" } else { "DEBIT_CARD" }.to_string());
    }
    if lower.contains("card") {
        return Some("CARD".to_string());
    }
    if matches!(
        bank,
        "M-Pesa"
            | "Tigo Pesa"
            | "Selcom Pesa"
            | "Mixx by Yas"
            | "E-Mola"
            | "bKash"
            | "Telebirr"
            | "Orange Money Jordan"
            | "STC Bank"
            | "Mobily Pay"
            | "OPay"
    ) {
        return Some("WALLET".to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_global_senders_across_all_regions() {
        let cases = [
            // Americas
            ("CHASE", "Chase"),
            ("CHASEUK", "Chase UK"),
            ("SCHWAB", "Charles Schwab"),
            ("CITIBANK", "Citi"),
            ("DISCOVER", "Discover"),
            ("HUNTINGTON", "Huntington"),
            ("NAVYFED", "Navy Federal"),
            ("ADELFI", "AdelFi"),
            ("ALTANA", "Altana FCU"),
            ("CITIZENS", "Citizens Bank"),
            ("OLDHICKORY", "Old Hickory"),
            ("BANCOLOMBIA", "Bancolombia"),
            ("BANCOAGRICOLA", "Banco Agricola"),
            ("CUSCATLAN", "Banco Cuscatlan"),
            ("PROMERICA", "Banco Promerica"),
            // Europe
            ("MONZO", "Monzo"),
            ("REVOLUT", "Revolut"),
            ("TRADING212", "Trading 212"),
            ("SPARKASSE", "Sparkasse Rhein-Maas"),
            ("FINECO", "Fineco"),
            ("BPCE", "BPCE"),
            ("ENPARA", "Enpara"),
            ("MILLENNIUM", "Millennium BCP"),
            ("MBANKCZ", "mBank CZ"),
            ("PRIORBANK", "Priorbank"),
            ("BELARUSBANK", "Belarusbank"),
            ("TBANK", "T-Bank"),
            // Middle East / MENA
            ("EMIRATESNBD", "Emirates NBD"),
            ("EMIRATESISLAMIC", "Emirates Islamic"),
            ("ADCB", "ADCB"),
            ("FAB", "FAB"),
            ("MASHREQ", "Mashreq"),
            ("MASHREQEG", "Mashreq Egypt"),
            ("DUBAIFIRST", "Dubai First"),
            ("LIVBANK", "Liv Bank"),
            ("DOHABANK", "Doha Bank"),
            ("QNB", "QNB"),
            ("BANKMUSCAT", "Bank Muscat"),
            ("BANKETIHAD", "Bank Al Etihad"),
            ("ARABBANK", "Arab Bank"),
            ("IIAB", "Islamic International Arab Bank"),
            ("JIB", "Jordan Islamic Bank"),
            ("SAFWABANK", "Safwa Islamic Bank"),
            ("ORANGEMONEY", "Orange Money Jordan"),
            ("ALRAJHI", "Al Rajhi"),
            ("ALAHLI", "SNB Al Ahli"),
            ("ALINMA", "Alinma"),
            ("D360BANK", "D360"),
            ("STCPAY", "STC Bank"),
            ("BARQ", "Barq"),
            ("BSF", "BSF"),
            ("SABB", "SABB"),
            ("MOBILYPAY", "Mobily Pay"),
            ("CIB", "CIB Egypt"),
            ("BANQUEMISR", "Banque Misr"),
            ("NBE", "National Bank of Egypt"),
            ("MELLAT", "Mellat"),
            ("MELLI", "Melli"),
            ("PARSIAN", "Parsian"),
            ("PASARGAD", "Pasargad"),
            ("BANKINO", "Bankino"),
            ("BLUBANK", "BluBank"),
            ("REFAH", "Refah"),
            // South Asia
            ("BKASH", "bKash"),
            ("BRACBANK", "BRAC Bank"),
            ("CITYBANK", "City Bank Bangladesh"),
            ("IFICBANK", "IFIC Bangladesh"),
            ("STANCHARTBD", "Standard Chartered Bangladesh"),
            ("NABILBANK", "Nabil Bank"),
            ("EVERESTBANK", "Everest Bank"),
            ("NMBBANK", "NMB Bank"),
            ("SIDDHARTHA", "Siddhartha Bank"),
            ("LAXMIBANK", "Laxmi Sunrise Bank"),
            ("NEPALBANK", "Nepal Bank"),
            ("NEPALSBI", "Nepal SBI"),
            ("PRIMEBANK", "Prime Commercial Bank"),
            ("LUMBINI", "Lumbini Bikas Bank"),
            ("MACHHAPUCHHRE", "Machhapuchhre Bank"),
            ("MANJUSHREE", "Manjushree Finance"),
            ("SCBNP", "Standard Chartered Nepal"),
            ("COMBANK", "Commercial Bank Sri Lanka"),
            ("HNB", "HNB"),
            ("NDB", "NDB"),
            ("NTB", "Nations Trust Bank"),
            ("NSB", "NSB"),
            ("SAMPATH", "Sampath Bank"),
            // Southeast Asia
            ("KBANK", "Kasikornbank"),
            ("BANGKOKBANK", "Bangkok Bank"),
            ("SCBTH", "Siam Commercial Bank"),
            ("KRUNGSRI", "Krungsri"),
            ("KRUNGTHAI", "Krung Thai Bank"),
            ("TTB", "TTB"),
            ("UOBTHAILAND", "UOB Thailand"),
            ("GSB", "GSB"),
            ("BAAC", "BAAC"),
            ("KTCCARD", "KTC Credit Card"),
            ("CIMBTHAI", "CIMB Thai"),
            // Africa
            ("MPESA", "M-Pesa"),
            ("M-PESA", "M-Pesa"),
            ("TIGOPESA", "Tigo Pesa"),
            ("SELCOMPESA", "Selcom Pesa"),
            ("MIXX", "Mixx by Yas"),
            ("E-MOLA", "E-Mola"),
            ("ACCESSBANK", "Access Bank"),
            ("GTBANK", "GTBank"),
            ("ZENITH", "Zenith Bank"),
            ("KEYSTONE", "Keystone Bank"),
            ("MONIEPOINT", "Moniepoint"),
            ("OPAY", "OPay"),
            ("VFD", "VFD"),
            ("JAIZ", "Jaiz Bank"),
            ("SCBNG", "Standard Chartered Nigeria"),
            ("CBE", "CBE"),
            ("AWASH", "Awash Bank"),
            ("ABYSSINIA", "Bank of Abyssinia"),
            ("DASHEN", "Dashen Bank"),
            ("SIKET", "Siket Bank"),
            ("ZAMZAM", "ZamZam Bank"),
            ("ZEMEN", "Zemen Bank"),
            ("TELEBIRR", "Telebirr"),
            ("EQUITY", "Equity Bank Kenya"),
            ("CRDB", "CRDB"),
            ("DTB", "Diamond Trust Bank"),
            ("NMBTZ", "NMB Tanzania"),
            ("STDBANK", "Standard Bank Mozambique"),
        ];

        for (sender, expected) in cases {
            assert_eq!(global_bank_name(sender), Some(expected), "sender={sender}");
        }
    }

    #[test]
    fn parses_chase_debit_and_credit() {
        let spend = parse_global_bank_sms(
            "CHASE",
            "Chase: You spent $45.67 at AMAZON.COM with your credit card ending in 1234. Avl Limit: $4,954.33.",
        )
        .expect("chase spend");
        assert_eq!(spend.amount_paise, 4_567);
        assert!(!spend.is_income);
        assert_eq!(spend.merchant, "AMAZON.COM");
        assert_eq!(spend.account_mask.as_deref(), Some("1234"));
        assert_eq!(spend.balance_paise, None);
        assert_eq!(spend.bank_name.as_deref(), Some("Chase"));
        assert_eq!(spend.payment_method.as_deref(), Some("CREDIT_CARD"));

        let income = parse_global_bank_sms(
            "CHASE",
            "Chase: A $1,200.00 direct deposit was credited to your account ending in 5678 from ACME CORP. Bal: $3,400.00.",
        )
        .expect("chase deposit");
        assert_eq!(income.amount_paise, 120_000);
        assert!(income.is_income);
        assert_eq!(income.merchant, "ACME CORP");
        assert_eq!(income.account_mask.as_deref(), Some("5678"));
        assert_eq!(income.balance_paise, Some(340_000));
    }

    #[test]
    fn parses_monzo_spend_and_income() {
        let spend = parse_global_bank_sms(
            "MONZO",
            "Monzo: You spent £12.50 at Pret A Manger with card ending 4321. New balance: £287.50.",
        )
        .expect("monzo spend");
        assert_eq!(spend.amount_paise, 1_250);
        assert!(!spend.is_income);
        assert_eq!(spend.merchant, "Pret A Manger");
        assert_eq!(spend.account_mask.as_deref(), Some("4321"));
        assert_eq!(spend.balance_paise, Some(28_750));
        assert_eq!(spend.bank_name.as_deref(), Some("Monzo"));

        let income = parse_global_bank_sms(
            "MONZO",
            "Monzo: You received £250.00 from Alice Smith. New balance: £537.50.",
        )
        .expect("monzo receive");
        assert_eq!(income.amount_paise, 25_000);
        assert!(income.is_income);
        assert_eq!(income.merchant, "Alice Smith");
        assert_eq!(income.balance_paise, Some(53_750));
    }

    #[test]
    fn parses_emirates_nbd_and_masks_available_limit() {
        let card = parse_global_bank_sms(
            "EMIRATESNBD",
            "Purchase of AED 125.00 at CARREFOUR with Credit Card ending 4321. Avl Limit AED 14,875.00.",
        )
        .expect("enbd card");
        assert_eq!(card.amount_paise, 12_500);
        assert!(!card.is_income);
        assert_eq!(card.merchant, "CARREFOUR");
        assert_eq!(card.account_mask.as_deref(), Some("4321"));
        assert_eq!(card.balance_paise, None);
        assert_eq!(card.bank_name.as_deref(), Some("Emirates NBD"));
        assert_eq!(card.payment_method.as_deref(), Some("CREDIT_CARD"));

        let credit = parse_global_bank_sms(
            "ENBD",
            "Your A/C XXXXXX7890 has been credited with AED 5,000.00 from EMIRATES AIRLINE. Avl Bal AED 12,500.00.",
        )
        .expect("enbd credit");
        assert_eq!(credit.amount_paise, 500_000);
        assert!(credit.is_income);
        assert_eq!(credit.account_mask.as_deref(), Some("7890"));
        assert_eq!(credit.merchant, "EMIRATES AIRLINE");
        assert_eq!(credit.balance_paise, Some(1_250_000));
    }

    #[test]
    fn parses_al_rajhi_spend_and_transfer() {
        let p = parse_global_bank_sms(
            "ALRAJHI",
            "AlRajhi: Purchase SAR 85.00 at PANDA SUPERMARKET by Card ending 1234. Avl Bal SAR 4,915.00. Ref: RJ12345678.",
        )
        .expect("al rajhi purchase");
        assert_eq!(p.amount_paise, 8_500);
        assert!(!p.is_income);
        assert_eq!(p.merchant, "PANDA SUPERMARKET");
        assert_eq!(p.account_mask.as_deref(), Some("1234"));
        assert_eq!(p.balance_paise, Some(491_500));
        assert_eq!(p.upi_ref.as_deref(), Some("RJ12345678"));
        assert_eq!(p.bank_name.as_deref(), Some("Al Rajhi"));
    }

    #[test]
    fn parses_bkash_receive_and_payment() {
        let recv = parse_global_bank_sms(
            "BKASH",
            "You have received Tk 1,500.00 from 01711223344. Fee Tk 0.00. Balance Tk 3,250.00. TrxID BK12345678.",
        )
        .expect("bkash receive");
        assert_eq!(recv.amount_paise, 150_000);
        assert!(recv.is_income);
        assert_eq!(recv.merchant, "01711223344");
        assert_eq!(recv.balance_paise, Some(325_000));
        assert_eq!(recv.upi_ref.as_deref(), Some("BK12345678"));
        assert_eq!(recv.bank_name.as_deref(), Some("bKash"));
        assert_eq!(recv.payment_method.as_deref(), Some("WALLET"));

        let pay = parse_global_bank_sms(
            "BKASH",
            "Payment of Tk 450.00 to DARAZ BANGLADESH is successful. Balance Tk 2,800.00. TrxID BK99887766.",
        )
        .expect("bkash payment");
        assert_eq!(pay.amount_paise, 45_000);
        assert!(!pay.is_income);
        assert_eq!(pay.merchant, "DARAZ BANGLADESH");
        assert_eq!(pay.balance_paise, Some(280_000));
        assert_eq!(pay.upi_ref.as_deref(), Some("BK99887766"));
    }

    #[test]
    fn parses_kasikornbank_kbank_thailand() {
        let spend = parse_global_bank_sms(
            "KBANK",
            "KBank: Paid THB 350.00 at 7-ELEVEN via K PLUS from A/C x1234. Avail Bal THB 12,650.00.",
        )
        .expect("kbank spend");
        assert_eq!(spend.amount_paise, 35_000);
        assert!(!spend.is_income);
        assert_eq!(spend.merchant, "7-ELEVEN");
        assert_eq!(spend.account_mask.as_deref(), Some("1234"));
        assert_eq!(spend.balance_paise, Some(1_265_000));
        assert_eq!(spend.bank_name.as_deref(), Some("Kasikornbank"));

        let income = parse_global_bank_sms(
            "KASIKORNBANK",
            "KBank: Deposit/Transfer in THB 1,500.00 to A/C x1234 from SOMCHAI. Bal THB 14,150.00.",
        )
        .expect("kbank income");
        assert_eq!(income.amount_paise, 150_000);
        assert!(income.is_income);
        assert_eq!(income.merchant, "SOMCHAI");
        assert_eq!(income.balance_paise, Some(1_415_000));
    }

    #[test]
    fn parses_mpesa_sent_and_received() {
        let sent = parse_global_bank_sms(
            "M-PESA",
            "UC12AB34CD Confirmed. Ksh 1,500.00 sent to JOHN KAMAU 0712345678 on 15/1/27 at 2:30 PM. New M-PESA balance is Ksh 3,450.00.",
        )
        .expect("mpesa sent");
        assert_eq!(sent.amount_paise, 150_000);
        assert!(!sent.is_income);
        assert_eq!(sent.merchant, "JOHN KAMAU");
        assert_eq!(sent.balance_paise, Some(345_000));
        assert_eq!(sent.upi_ref.as_deref(), Some("UC12AB34CD"));
        assert_eq!(sent.bank_name.as_deref(), Some("M-Pesa"));
        assert_eq!(sent.payment_method.as_deref(), Some("WALLET"));

        let recv = parse_global_bank_sms(
            "MPESA",
            "UC12AB34CE Confirmed. You have received Ksh 2,000.00 from JANE WANJIKU 0722334455 on 15/1/27. New M-PESA balance is Ksh 5,450.00.",
        )
        .expect("mpesa recv");
        assert_eq!(recv.amount_paise, 200_000);
        assert!(recv.is_income);
        assert_eq!(recv.merchant, "JANE WANJIKU");
        assert_eq!(recv.balance_paise, Some(545_000));
        assert_eq!(recv.upi_ref.as_deref(), Some("UC12AB34CE"));
    }

    #[test]
    fn parses_nabil_bank_nepal() {
        let debit = parse_global_bank_sms(
            "NABIL",
            "Dear Customer, Your A/C 001***1234 has been debited by NPR 1,500.00 on 15/01/2027 at BHATBHATENI. Avl Bal: NPR 25,000.00.",
        )
        .expect("nabil debit");
        assert_eq!(debit.amount_paise, 150_000);
        assert!(!debit.is_income);
        assert_eq!(debit.account_mask.as_deref(), Some("1234"));
        assert_eq!(debit.merchant, "BHATBHATENI");
        assert_eq!(debit.balance_paise, Some(2_500_000));
        assert_eq!(debit.bank_name.as_deref(), Some("Nabil Bank"));

        let credit = parse_global_bank_sms(
            "NABILBANK",
            "Dear Customer, Your A/C 001***1234 has been credited with NPR 5,000.00 on 15/01/2027 from RAM BAHADUR. Avl Bal: NPR 30,000.00.",
        )
        .expect("nabil credit");
        assert_eq!(credit.amount_paise, 500_000);
        assert!(credit.is_income);
        assert_eq!(credit.merchant, "RAM BAHADUR");
        assert_eq!(credit.balance_paise, Some(3_000_000));
    }

    #[test]
    fn rejects_non_matching_senders_and_otp_or_declined_messages() {
        for sender in ["", "HDFCBK", "SBIUPI", "ZOMATO", "9876543210"] {
            assert_eq!(global_bank_name(sender), None, "sender={sender}");
            assert_eq!(
                parse_global_bank_sms(
                    sender,
                    "You spent $50.00 at AMAZON.COM with card ending 1234. New balance: $500.00."
                ),
                None,
                "sender={sender}"
            );
        }

        // Promotional DLT suffix rejected
        assert_eq!(
            parse_global_bank_sms(
                "VM-CHASE-P",
                "You spent $50.00 at AMAZON.COM with card ending 1234."
            ),
            None
        );

        // OTP rejections
        assert_eq!(
            parse_global_bank_sms(
                "CHASE",
                "482910 is your OTP for $240.00 purchase at APPLE. Do not share this code."
            ),
            None
        );
        assert_eq!(
            parse_global_bank_sms(
                "EMIRATESNBD",
                "Use verification code 991234 for AED 500.00 transaction. Never share OTP."
            ),
            None
        );

        // Declined / failed rejections
        assert_eq!(
            parse_global_bank_sms(
                "MONZO",
                "Your £45.00 payment at TfL was declined due to insufficient funds."
            ),
            None
        );
        assert_eq!(
            parse_global_bank_sms("ALRAJHI", "Transaction of SAR 150.00 at JARIR failed."),
            None
        );

        // Available-limit-only message must never extract limit as transaction amount
        assert_eq!(
            parse_global_bank_sms(
                "EMIRATESNBD",
                "Your Credit Card ending 4321 was spent alert. Available Limit: AED 14,875.00."
            ),
            None
        );
    }
}
