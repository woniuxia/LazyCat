//! Base64 纯逻辑，B 阶段试点从主仓移植：
//! - 判型与解码类型决策移植自 `apps/desktop/src/utils/base64.ts`
//!   （`detectBase64Kind` / `resolveBase64DecodeKind`，用例口径对齐
//!   `base64.test.ts`）。
//! - 编解码语义对齐主仓 `apps/desktop/src-tauri/src/tools/encode.rs`：
//!   `STANDARD`（带 padding）与 `URL_SAFE_NO_PAD`，解码错误文案沿用
//!   `base64 decode failed: {e}` / `base64url decode failed: {e}`，解码结果
//!   以 `String::from_utf8_lossy` 展示。

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetectedKind {
    None,
    Standard,
    UrlSafe,
    Ambiguous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolvedKind {
    Standard,
    UrlSafe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Encode,
    Decode,
}

/// 一次实时计算的完整结果：输出文本、错误文案、以及建议同步到变体开关的
/// 解码类型（`None` 表示不同步：编码方向或判型失败时）。
pub struct Base64Outcome {
    pub output: String,
    pub error: Option<String>,
    pub resolved_kind: Option<ResolvedKind>,
}

pub fn encode_bytes(input: &[u8], url_safe: bool) -> String {
    if url_safe {
        URL_SAFE_NO_PAD.encode(input)
    } else {
        STANDARD.encode(input)
    }
}

pub fn encode(input: &str, url_safe: bool) -> String {
    encode_bytes(input.as_bytes(), url_safe)
}

/// 严格解码：字符集、padding 规则与 canonical trailing bits 全部校验。
pub fn decode(input: &str, url_safe: bool) -> Result<Vec<u8>, String> {
    let decoded = if url_safe {
        URL_SAFE_NO_PAD
            .decode(input)
            .map_err(|error| format!("base64url decode failed: {error}"))?
    } else {
        STANDARD
            .decode(input)
            .map_err(|error| format!("base64 decode failed: {error}"))?
    };
    Ok(decoded)
}

pub fn decode_text(input: &str, url_safe: bool) -> Result<String, String> {
    decode(input, url_safe).map(|bytes| String::from_utf8_lossy(&bytes).to_string())
}

pub fn detect_kind(input: &str) -> DetectedKind {
    if input.trim().is_empty() {
        return DetectedKind::None;
    }
    if input.chars().any(char::is_whitespace) {
        return DetectedKind::None;
    }
    let bytes = input.as_bytes();
    let in_alphabet =
        |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=' | b'-' | b'_');
    if !bytes.iter().all(|byte| in_alphabet(*byte)) {
        return DetectedKind::None;
    }
    // 字符集闸门保证输入为纯 ASCII，按字节处理与 TS 的下标语义等价。
    let has_standard_exclusive = bytes.contains(&b'+') || bytes.contains(&b'/');
    let has_url_safe_exclusive = bytes.contains(&b'-') || bytes.contains(&b'_');
    if has_standard_exclusive && has_url_safe_exclusive {
        return DetectedKind::None;
    }
    if has_url_safe_exclusive {
        return if is_valid_for_kind(input, ResolvedKind::UrlSafe) {
            DetectedKind::UrlSafe
        } else {
            DetectedKind::None
        };
    }
    if has_standard_exclusive {
        return if is_valid_for_kind(input, ResolvedKind::Standard) {
            DetectedKind::Standard
        } else {
            DetectedKind::None
        };
    }
    if bytes.contains(&b'=') {
        return if is_valid_for_kind(input, ResolvedKind::Standard) {
            DetectedKind::Standard
        } else {
            DetectedKind::None
        };
    }
    let standard_valid = is_valid_for_kind(input, ResolvedKind::Standard);
    let url_safe_valid = is_valid_for_kind(input, ResolvedKind::UrlSafe);
    if standard_valid && url_safe_valid {
        return DetectedKind::Ambiguous;
    }
    if standard_valid {
        return DetectedKind::Standard;
    }
    if url_safe_valid {
        return DetectedKind::UrlSafe;
    }
    DetectedKind::None
}

pub fn resolve_decode_kind(
    detected: DetectedKind,
    manual_choice: Option<ResolvedKind>,
    current: ResolvedKind,
) -> ResolvedKind {
    match detected {
        DetectedKind::Standard => ResolvedKind::Standard,
        DetectedKind::UrlSafe => ResolvedKind::UrlSafe,
        DetectedKind::Ambiguous => manual_choice.unwrap_or(ResolvedKind::Standard),
        DetectedKind::None => current,
    }
}

/// 实时计算的入口：编码方向直接按变体编码；解码方向先判型再决策使用哪套
/// 字母表，判型失败时沿用当前变体尝试解码（与主仓 EncodePanel 的
/// `runBase64` + `resolveBase64DecodeKind` 流程一致）。
pub fn run(
    input: &str,
    direction: Direction,
    url_safe: bool,
    manual_choice: Option<ResolvedKind>,
) -> Base64Outcome {
    match direction {
        Direction::Encode => Base64Outcome {
            output: encode(input, url_safe),
            error: None,
            resolved_kind: None,
        },
        Direction::Decode => {
            let detected = detect_kind(input);
            let current = if url_safe {
                ResolvedKind::UrlSafe
            } else {
                ResolvedKind::Standard
            };
            let resolved = resolve_decode_kind(detected, manual_choice, current);
            let resolved_kind = match detected {
                DetectedKind::None => None,
                DetectedKind::Standard | DetectedKind::UrlSafe | DetectedKind::Ambiguous => {
                    Some(resolved)
                }
            };
            match decode_text(input, resolved == ResolvedKind::UrlSafe) {
                Ok(output) => Base64Outcome {
                    output,
                    error: None,
                    resolved_kind,
                },
                Err(error) => Base64Outcome {
                    output: String::new(),
                    error: Some(error),
                    resolved_kind,
                },
            }
        }
    }
}

fn is_valid_for_kind(input: &str, kind: ResolvedKind) -> bool {
    if input.is_empty() {
        return false;
    }
    let allow_padding = kind == ResolvedKind::Standard;
    let padding_start = input.find('=');
    let mut payload = input;
    let mut padding_count = 0usize;
    if let Some(padding_start) = padding_start {
        if !allow_padding {
            return false;
        }
        payload = &input[..padding_start];
        padding_count = input.len() - padding_start;
        if !input[padding_start..].bytes().all(|byte| byte == b'=') {
            return false;
        }
        if padding_count > 2 {
            return false;
        }
        let remainder = payload.len() % 4;
        if remainder < 2 {
            return false;
        }
        if (remainder == 2 && padding_count != 2) || (remainder == 3 && padding_count != 1) {
            return false;
        }
    }
    let remainder = payload.len() % 4;
    if remainder == 1 {
        return false;
    }
    if allow_padding {
        if padding_count == 0 && input.len() % 4 != 0 {
            return false;
        }
    } else if padding_count > 0 {
        return false;
    }
    payload.bytes().all(|byte| alphabet_value(byte, kind).is_some())
        && has_canonical_trailing_bits(payload, kind)
}

fn has_canonical_trailing_bits(input: &str, kind: ResolvedKind) -> bool {
    let remainder = input.len() % 4;
    if remainder == 0 {
        return true;
    }
    let Some(last_value) = input.bytes().last().and_then(|byte| alphabet_value(byte, kind)) else {
        return false;
    };
    match remainder {
        2 => (last_value & 0b0000_1111) == 0,
        3 => (last_value & 0b0000_0011) == 0,
        _ => false,
    }
}

fn alphabet_value(byte: u8, kind: ResolvedKind) -> Option<u32> {
    match byte {
        b'A'..=b'Z' => Some(u32::from(byte - b'A')),
        b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
        b'+' | b'/' if kind == ResolvedKind::Standard => Some(if byte == b'+' { 62 } else { 63 }),
        b'-' | b'_' if kind == ResolvedKind::UrlSafe => Some(if byte == b'-' { 62 } else { 63 }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- detect_kind：用例口径对齐主仓 base64.test.ts ----

    #[test]
    fn detect_recognises_explicit_standard_input() {
        assert_eq!(detect_kind("Zg=="), DetectedKind::Standard);
        assert_eq!(detect_kind("/+wgVQA="), DetectedKind::Standard);
        assert_eq!(detect_kind("Zm9v"), DetectedKind::Ambiguous);
    }

    #[test]
    fn detect_recognises_url_safe_unpadded_input() {
        assert_eq!(detect_kind("_-wgVQA"), DetectedKind::UrlSafe);
        assert_eq!(detect_kind("Zg"), DetectedKind::UrlSafe);
        assert_eq!(detect_kind("Zm8"), DetectedKind::UrlSafe);
    }

    #[test]
    fn detect_recognises_shared_alphabet_ambiguous_input() {
        assert_eq!(detect_kind("test"), DetectedKind::Ambiguous);
        assert_eq!(detect_kind("TWFu"), DetectedKind::Ambiguous);
    }

    #[test]
    fn detect_rejects_illegal_trailing_bits() {
        assert_eq!(detect_kind("AB=="), DetectedKind::None);
        assert_eq!(detect_kind("ABC="), DetectedKind::None);
        assert_eq!(detect_kind("AB"), DetectedKind::None);
        assert_eq!(detect_kind("ABC"), DetectedKind::None);
    }

    #[test]
    fn detect_pins_short_plain_text() {
        assert_eq!(detect_kind("hello"), DetectedKind::None);
        assert_eq!(detect_kind("test"), DetectedKind::Ambiguous);
    }

    #[test]
    fn detect_rejects_whitespace_input() {
        assert_eq!(detect_kind(" Zg=="), DetectedKind::None);
        assert_eq!(detect_kind("Zg== "), DetectedKind::None);
        assert_eq!(detect_kind("Zg==\n"), DetectedKind::None);
        assert_eq!(detect_kind("Z g=="), DetectedKind::None);
    }

    #[test]
    fn detect_rejects_mixed_exclusive_alphabets() {
        assert_eq!(detect_kind("ab+/cd-_"), DetectedKind::None);
    }

    #[test]
    fn detect_rejects_empty_and_whitespace_only() {
        assert_eq!(detect_kind(""), DetectedKind::None);
        assert_eq!(detect_kind("   "), DetectedKind::None);
        assert_eq!(detect_kind("\t\r\n"), DetectedKind::None);
    }

    #[test]
    fn detect_rejects_padded_url_safe_input() {
        assert_eq!(detect_kind("_-wgVQA="), DetectedKind::None);
    }

    #[test]
    fn detect_rejects_url_safe_remainder_one() {
        assert_eq!(detect_kind("abcd-"), DetectedKind::None);
    }

    // ---- resolve_decode_kind：对齐主仓 base64.test.ts ----

    #[test]
    fn resolve_prefers_detected_kind_over_manual_choice() {
        assert_eq!(
            resolve_decode_kind(
                DetectedKind::Standard,
                Some(ResolvedKind::UrlSafe),
                ResolvedKind::UrlSafe,
            ),
            ResolvedKind::Standard,
        );
        assert_eq!(
            resolve_decode_kind(
                DetectedKind::UrlSafe,
                Some(ResolvedKind::Standard),
                ResolvedKind::Standard,
            ),
            ResolvedKind::UrlSafe,
        );
    }

    #[test]
    fn resolve_ambiguous_prefers_manual_then_standard() {
        assert_eq!(
            resolve_decode_kind(
                DetectedKind::Ambiguous,
                Some(ResolvedKind::UrlSafe),
                ResolvedKind::Standard,
            ),
            ResolvedKind::UrlSafe,
        );
        assert_eq!(
            resolve_decode_kind(DetectedKind::Ambiguous, None, ResolvedKind::UrlSafe),
            ResolvedKind::Standard,
        );
    }

    #[test]
    fn resolve_none_keeps_current_kind() {
        assert_eq!(
            resolve_decode_kind(
                DetectedKind::None,
                Some(ResolvedKind::Standard),
                ResolvedKind::UrlSafe,
            ),
            ResolvedKind::UrlSafe,
        );
    }

    // ---- encode / decode：对齐主仓 encode.rs 的引擎口径与错误文案 ----

    #[test]
    fn encode_standard_pads_and_url_safe_omits_padding() {
        assert_eq!(encode("hello", false), "aGVsbG8=");
        assert_eq!(encode("hello", true), "aGVsbG8");
        assert_eq!(encode("foobar", false), "Zm9vYmFy");
    }

    #[test]
    fn encode_url_safe_swaps_alphabet_and_drops_padding() {
        let standard = encode("a+b/c?d=e", false);
        let url_safe = encode("a+b/c?d=e", true);
        assert!(standard.contains(['+', '/']));
        assert_eq!(url_safe, standard.replace('+', "-").replace('/', "_"));
        assert!(!url_safe.contains(['+', '/', '=']));
    }

    #[test]
    fn decode_matches_backend_error_text() {
        assert!(decode("hello", false).unwrap_err().starts_with("base64 decode failed: "));
        assert!(decode("hello", true).unwrap_err().starts_with("base64url decode failed: "));
    }

    #[test]
    fn decode_rejects_invalid_and_non_canonical_input() {
        assert!(decode("AB==", false).is_err());
        assert!(decode("ABC=", false).is_err());
        assert!(decode("Z g=", false).is_err());
        assert!(decode("Zg", false).is_err(), "standard engine requires padding");
        assert!(decode("Zg==", true).is_err(), "url-safe engine rejects padding");
    }

    #[test]
    fn decode_text_round_trips_unicode() {
        let input = "Hello, 懒猫 😺";
        assert_eq!(decode_text(&encode(input, false), false).unwrap(), input);
    }

    #[test]
    fn decode_recovers_binary_bytes_exactly() {
        let bytes: Vec<u8> = (0..=255u8).collect();
        let encoded = encode_bytes(&bytes, true);
        assert_eq!(decode(&encoded, true).unwrap(), bytes);
    }

    // ---- run：实时计算流程（镜像 EncodePanel.runBase64 决策链） ----

    #[test]
    fn run_encode_uses_selected_variant_without_sync() {
        let outcome = run("hello", Direction::Encode, false, Some(ResolvedKind::UrlSafe));
        assert_eq!(outcome.output, "aGVsbG8=");
        assert!(outcome.error.is_none());
        assert_eq!(outcome.resolved_kind, None);
    }

    #[test]
    fn run_decode_detects_kind_and_syncs_variant() {
        let outcome = run("Zg==", Direction::Decode, true, Some(ResolvedKind::UrlSafe));
        assert_eq!(outcome.output, "f");
        assert!(outcome.error.is_none());
        assert_eq!(outcome.resolved_kind, Some(ResolvedKind::Standard));

        let outcome = run("Zg", Direction::Decode, false, None);
        assert_eq!(outcome.output, "f");
        assert_eq!(outcome.resolved_kind, Some(ResolvedKind::UrlSafe));
    }

    #[test]
    fn run_decode_reports_invalid_input_as_error() {
        let outcome = run("hello", Direction::Decode, false, None);
        assert_eq!(outcome.output, "");
        assert!(outcome
            .error
            .unwrap_or_default()
            .starts_with("base64 decode failed: "));
    }

    #[test]
    fn run_decode_empty_input_stays_clean() {
        let outcome = run("", Direction::Decode, false, None);
        assert_eq!(outcome.output, "");
        assert!(outcome.error.is_none());
        assert_eq!(outcome.resolved_kind, None);
    }
}
