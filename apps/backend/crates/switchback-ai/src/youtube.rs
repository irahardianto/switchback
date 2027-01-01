//! Safe `YouTube` search deep-link builder using strict RFC 3986 percent-encoding.
//!
//! Switchback never exposes raw LLM-supplied URLs to athletes. All form-cue links
//! are constructed server-side from validated plain-text exercise search queries.

use std::fmt::Write as _;

use crate::error::AiError;

/// Immutable origin and path prefix for all generated `YouTube` search links.
pub const YOUTUBE_SEARCH_PREFIX: &str = "https://www.youtube.com/results?search_query=";

/// Maximum permitted character count for a form-cue search query.
pub const MAX_YOUTUBE_QUERY_LEN: usize = 200;

const BLOCKED_SUBSTRINGS: [&str; 8] = [
    "://",
    "javascript:",
    "data:",
    "vbscript:",
    "file:",
    "<",
    ">",
    "\\",
];

const BLOCKED_PREFIXES: [&str; 4] = ["http:", "https:", "www.", "//"];

/// Encodes UTF-8 bytes according to strict RFC 3986 Section 2.3 (unreserved set only).
///
/// Unreserved bytes (`A-Z`, `a-z`, `0-9`, `-`, `.`, `_`, `~`) remain literal; every
/// other byte (including space as `%20`) is formatted as uppercase `%XX`.
#[must_use]
pub fn percent_encode_rfc3986(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if is_rfc3986_unreserved(byte) {
            out.push(char::from(byte));
        } else {
            // Writing hex bytes into a String is infallible.
            let _ = write!(&mut out, "%{byte:02X}");
        }
    }
    out
}

/// Builds a safe `YouTube` search URL from a plain-text exercise query.
///
/// Rejects empty inputs, control characters, markup characters, embedded URL schemes,
/// and overly long queries so untrusted or hallucinated strings cannot inject links.
///
/// # Errors
/// Returns [`AiError::BadRequest`] if `raw_query` fails safety validation.
pub fn build_youtube_search_url(raw_query: &str) -> Result<String, AiError> {
    if raw_query.chars().any(char::is_control) {
        return Err(AiError::BadRequest(
            "youtube search query contains control characters".to_owned(),
        ));
    }
    let normalized = collapse_whitespace(raw_query);
    if normalized.is_empty() {
        return Err(AiError::BadRequest(
            "youtube search query cannot be empty".to_owned(),
        ));
    }
    if normalized.chars().count() > MAX_YOUTUBE_QUERY_LEN {
        return Err(AiError::BadRequest(format!(
            "youtube search query exceeds {MAX_YOUTUBE_QUERY_LEN} characters"
        )));
    }
    validate_no_url_injection(&normalized)?;

    let encoded = percent_encode_rfc3986(&normalized);
    Ok(format!("{YOUTUBE_SEARCH_PREFIX}{encoded}"))
}

/// Verifies that `url` strictly conforms to the generated `YouTube` search link format.
#[must_use]
pub fn is_safe_youtube_search_url(url: &str) -> bool {
    let Some(query) = url.strip_prefix(YOUTUBE_SEARCH_PREFIX) else {
        return false;
    };
    if query.is_empty() || url.chars().any(char::is_control) {
        return false;
    }
    let bytes = query.as_bytes();
    let mut idx = 0;
    while idx < bytes.len() {
        let byte = bytes[idx];
        if is_rfc3986_unreserved(byte) {
            idx += 1;
        } else if byte == b'%'
            && idx + 2 < bytes.len()
            && bytes[idx + 1].is_ascii_hexdigit()
            && bytes[idx + 2].is_ascii_hexdigit()
        {
            idx += 3;
        } else {
            return false;
        }
    }
    true
}

const fn is_rfc3986_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
}

fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn validate_no_url_injection(query: &str) -> Result<(), AiError> {
    let lower = query.to_ascii_lowercase();
    if BLOCKED_SUBSTRINGS
        .iter()
        .any(|needle| lower.contains(needle))
    {
        return Err(AiError::BadRequest(
            "youtube search query must not contain URLs or markup".to_owned(),
        ));
    }
    if BLOCKED_PREFIXES
        .iter()
        .any(|prefix| lower.starts_with(prefix))
    {
        return Err(AiError::BadRequest(
            "youtube search query must not be a URL".to_owned(),
        ));
    }
    if query.contains(['"', '\'']) {
        return Err(AiError::BadRequest(
            "youtube search query contains disallowed quote characters".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_percent_encode_rfc3986_encodes_reserved_and_unicode() {
        assert_eq!(percent_encode_rfc3986("AZaz09-._~"), "AZaz09-._~");
        assert_eq!(
            percent_encode_rfc3986("hip hinge & glutes?a=1#b"),
            "hip%20hinge%20%26%20glutes%3Fa%3D1%23b"
        );
        assert_eq!(percent_encode_rfc3986("café"), "caf%C3%A9");
    }

    #[test]
    fn test_build_youtube_search_url_normalizes_whitespace_and_encodes() {
        let url = build_youtube_search_url("  single-leg   glute bridge form  ").unwrap();
        assert_eq!(
            url,
            "https://www.youtube.com/results?search_query=single-leg%20glute%20bridge%20form"
        );
        assert!(is_safe_youtube_search_url(&url));
    }

    #[test]
    fn test_build_youtube_search_url_encodes_query_delimiters_safely() {
        let url = build_youtube_search_url("90/90 hip mobility?v=1&t=20").unwrap();
        assert_eq!(
            url,
            "https://www.youtube.com/results?search_query=90%2F90%20hip%20mobility%3Fv%3D1%26t%3D20"
        );
        assert!(is_safe_youtube_search_url(&url));
    }

    #[test]
    fn test_build_youtube_search_url_rejects_control_chars_and_injections() {
        let bad_inputs = [
            "",
            "   ",
            "glute\nbridge",
            "glute\0bridge",
            "glute\tbridge",
            "https://evil.example/watch?v=1",
            "http://evil.example",
            "check https://evil.example now",
            "javascript:alert(1)",
            "data:text/html,<script>",
            "www.evil.example",
            "//evil.example/foo",
            "drill <script>alert(1)</script>",
            "drill \"quoted\"",
            "drill\\path",
        ];
        for bad in bad_inputs {
            assert!(
                build_youtube_search_url(bad).is_err(),
                "expected rejection for {bad:?}"
            );
        }
        let too_long = "a".repeat(MAX_YOUTUBE_QUERY_LEN + 1);
        assert!(build_youtube_search_url(&too_long).is_err());
    }

    #[test]
    fn test_is_safe_youtube_search_url_rejects_tampered_links() {
        assert!(!is_safe_youtube_search_url(
            "https://evil.example/results?search_query=a"
        ));
        assert!(!is_safe_youtube_search_url(YOUTUBE_SEARCH_PREFIX));
        assert!(!is_safe_youtube_search_url(
            "https://www.youtube.com/results?search_query=a&list=bad"
        ));
        assert!(!is_safe_youtube_search_url(
            "https://www.youtube.com/results?search_query=a%2G"
        ));
        assert!(!is_safe_youtube_search_url(
            "https://www.youtube.com/results?search_query=has space"
        ));
    }
}
