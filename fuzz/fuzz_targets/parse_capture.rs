#![no_main]

use libfuzzer_sys::fuzz_target;

const MAX_CHARS: usize = 8192;

fuzz_target!(|data: &[u8]| {
    let lossy = String::from_utf8_lossy(data);
    let text: String = lossy.chars().take(MAX_CHARS).collect();
    let _ = kharcha_core::engine::parse(&text, "HDFCBK", 0);
    let _ = kharcha_core::parser::parse_upi_notification(&text);
});
