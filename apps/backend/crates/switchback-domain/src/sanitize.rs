//! Pure text sanitization and credential redaction helpers shared across backend crates.

/// Scrubs known credential prefixes (`Bearer `, `AIza`, `sk-`, `x-goog-api-key`) before debug logging.
#[must_use]
pub fn scrub_secret_patterns(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut idx = 0;
    while idx < input.len() {
        let rest = &input[idx..];
        if let Some((replacement, consumed)) = redact_next_secret(rest) {
            out.push_str(&rest[..replacement.prefix_len]);
            out.push_str("[REDACTED]");
            idx += consumed;
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

struct RedactionSpan {
    prefix_len: usize,
}

fn redact_next_secret(rest: &str) -> Option<(RedactionSpan, usize)> {
    if let Some(after_len) = match_prefix_ci(rest, "bearer ") {
        let consumed = after_len + token_span_len(&rest[after_len..]);
        return Some((
            RedactionSpan {
                prefix_len: after_len,
            },
            consumed,
        ));
    }
    if let Some(after_len) = match_prefix_ci(rest, "x-goog-api-key") {
        let tail = &rest[after_len..];
        let sep_len = tail
            .bytes()
            .take_while(|b| matches!(*b, b':' | b'=' | b' ' | b'\t' | b'"' | b'\''))
            .count();
        if sep_len > 0 {
            let prefix_len = after_len + sep_len;
            let consumed = prefix_len + token_span_len(&tail[sep_len..]);
            return Some((RedactionSpan { prefix_len }, consumed));
        }
        return None;
    }
    if rest.starts_with("AIza") || rest.starts_with("sk-") {
        return Some((RedactionSpan { prefix_len: 0 }, token_span_len(rest)));
    }
    None
}

fn match_prefix_ci(s: &str, prefix_lower: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let p_bytes = prefix_lower.as_bytes();
    if bytes.len() >= p_bytes.len() && bytes[..p_bytes.len()].eq_ignore_ascii_case(p_bytes) {
        Some(p_bytes.len())
    } else {
        None
    }
}

fn token_span_len(s: &str) -> usize {
    s.bytes()
        .take_while(|b| !matches!(*b, b' ' | b'\t' | b',' | b';' | b'"' | b'\'' | b'}' | b')'))
        .count()
}

#[cfg(test)]
mod tests {
    use super::scrub_secret_patterns;

    #[test]
    fn test_scrub_secret_patterns_redacts_known_prefixes() {
        let raw = "auth failed: Bearer tok123, AIzaTestKey99, sk-test-99, x-goog-api-key: keyXYZ";
        let scrubbed = scrub_secret_patterns(raw);
        assert_eq!(
            scrubbed,
            "auth failed: Bearer [REDACTED], [REDACTED], [REDACTED], x-goog-api-key: [REDACTED]"
        );
    }

    #[test]
    fn test_scrub_secret_patterns_leaves_bare_header_name_and_plain_text() {
        assert_eq!(
            scrub_secret_patterns("plain error text"),
            "plain error text"
        );
        assert_eq!(
            scrub_secret_patterns("missing x-goog-api-key"),
            "missing x-goog-api-key"
        );
        assert_eq!(
            scrub_secret_patterns("missing x-goog-api-key header in request"),
            "missing x-goog-api-key [REDACTED] in request"
        );
    }
}
