//! Small helpers shared across the server: signatures, channel naming rules
//! and JavaScript-compatible size calculations.

use hmac::{Hmac, KeyInit, Mac};
use md5::{Digest, Md5};
use serde_json::{Value, value::RawValue};
use sha2::Sha256;
use subtle::ConstantTimeEq;

/// Hex-encoded HMAC-SHA256, used for channel auth, the REST API and webhooks.
pub fn hmac_hex(secret: &str, data: &[u8]) -> String {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(data);
    hex::encode(mac.finalize().into_bytes())
}

pub fn md5_hex(data: &[u8]) -> String {
    hex::encode(Md5::digest(data))
}

/// Compare two secrets without leaking where they differ.
pub fn secure_eq(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

/// Verify a client-provided `<key>:<signature>` token over `data`.
pub fn token_is_valid(key: &str, secret: &str, data: &str, token: &str) -> bool {
    secure_eq(&format!("{key}:{}", hmac_hex(secret, data.as_bytes())), token)
}

pub fn is_presence_channel(name: &str) -> bool {
    name.starts_with("presence-")
}

// The original matches these patterns anywhere in the name, not only at the start. That is kept
// on purpose: anchoring the private check would silently make some protected channels public.
pub fn requires_auth(name: &str) -> bool {
    name.contains("private-") || name.contains("presence-")
}

pub fn is_caching_channel(name: &str) -> bool {
    name.contains("cache-")
}

pub fn is_client_event(name: &str) -> bool {
    name.contains("client-")
}

/// Pusher naming rules: an optional leading `#`, then `[-a-zA-Z0-9_=@,.;]+`.
pub fn is_valid_channel_name(name: &str) -> bool {
    let name = name.strip_prefix('#').unwrap_or(name);
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_=@,.;".contains(&b))
}

/// `String.length` in JavaScript counts UTF-16 units; configured limits are expressed in those.
pub fn js_len(s: &str) -> usize {
    if s.is_ascii() { s.len() } else { s.encode_utf16().count() }
}

/// Size in KB the way the original measures it: raw bytes for strings, JSON for anything else.
pub fn payload_kb(data: Option<&RawValue>) -> f64 {
    let Some(data) = data else { return 0.0 };
    let raw = data.get();
    let bytes = if raw.starts_with('"') {
        serde_json::from_str::<String>(raw).map_or(raw.len(), |s| s.len())
    } else {
        raw.len()
    };
    bytes as f64 / 1024.0
}

/// Like [`payload_kb`], but tolerates insignificant whitespace in non-string payloads.
pub fn exceeds_kb(data: Option<&RawValue>, limit: f64) -> bool {
    if payload_kb(data) <= limit {
        return false;
    }
    match data.map(RawValue::get) {
        Some(raw) if !raw.starts_with('"') => serde_json::from_str::<Value>(raw)
            .map_or(true, |v| v.to_string().len() as f64 / 1024.0 > limit),
        _ => true,
    }
}

/// JavaScript truthiness, plus the textual booleans that show up in config files and databases.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !matches!(s.trim().to_ascii_lowercase().as_str(), "" | "0" | "false" | "no" | "off"),
        _ => true,
    }
}

pub fn value_to_string(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

pub fn value_to_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok().filter(|n: &f64| n.is_finite()),
        _ => None,
    }
}

pub fn value_to_i64(v: &Value) -> Option<i64> {
    value_to_f64(v).map(|n| n as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(s: &str) -> Box<RawValue> {
        RawValue::from_string(s.to_owned()).unwrap()
    }

    #[test]
    fn signs_like_the_pusher_docs_example() {
        // Worked example from https://pusher.com/docs/channels/library_auth_reference/auth-signatures/
        let secret = "7ad3773142a6692b25b8";
        assert!(token_is_valid(
            "278d425bdf160c739803",
            secret,
            "1234.1234:private-foobar",
            "278d425bdf160c739803:58df8b0c36d6982b82c3ecf6b4662e34fe8c25bba48f5369f135bf843651c3a4",
        ));
        assert!(!token_is_valid("278d425bdf160c739803", secret, "1234.1234:private-foobar", ""));
    }

    #[test]
    fn channel_names() {
        for ok in ["a", "#server-to-user-1", "presence-a_b=c@d,e.f;g", "private-encrypted-x"] {
            assert!(is_valid_channel_name(ok), "{ok}");
        }
        for bad in ["", "#", "a b", "a#b", "##a", "a/b", "é", "a\n"] {
            assert!(!is_valid_channel_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn sizes_match_javascript() {
        assert_eq!(js_len("a😀"), 3);
        assert_eq!(payload_kb(Some(&raw(r#""é""#))), 2.0 / 1024.0);
        assert_eq!(payload_kb(Some(&raw(r#"{"a":1}"#))), 7.0 / 1024.0);
        assert!(!exceeds_kb(Some(&raw("{ \"a\" :      1 }")), 8.0 / 1024.0));
        assert!(exceeds_kb(Some(&raw(r#"{"a":1111}"#)), 8.0 / 1024.0));
    }
}
