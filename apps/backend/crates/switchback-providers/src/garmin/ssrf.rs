//! SSRF validation helpers for Garmin Connect Personal API base URLs.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

use crate::error::ProviderError;

/// Validates a Garmin base URL against SSRF policy and returns a normalized URL string without a
/// trailing slash.
///
/// # Errors
/// Returns [`ProviderError::SsrfRejected`] for unsafe schemes, credentials, queries, fragments,
/// metadata hostnames, private/link-local/CGNAT IPs, or non-allowlisted loopback addresses.
pub fn validate_base_url(raw: &str, allow_loopback_http: bool) -> Result<String, ProviderError> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).map_err(|_| ProviderError::SsrfRejected {
        reason: "base URL could not be parsed".to_owned(),
    })?;
    validate_url_components(&parsed)?;
    let host = parsed.host().ok_or_else(|| ProviderError::SsrfRejected {
        reason: "base URL must include a host".to_owned(),
    })?;

    let is_loopback = host_is_loopback(&host);
    validate_scheme_and_loopback(parsed.scheme(), is_loopback, allow_loopback_http)?;
    validate_host_safety(&host, allow_loopback_http)?;
    Ok(parsed.as_str().trim_end_matches('/').to_owned())
}

fn validate_url_components(parsed: &Url) -> Result<(), ProviderError> {
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ProviderError::SsrfRejected {
            reason: "embedded userinfo credentials are disallowed in base URL".to_owned(),
        });
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(ProviderError::SsrfRejected {
            reason: "query string and fragment are disallowed in base URL".to_owned(),
        });
    }
    Ok(())
}

fn validate_scheme_and_loopback(
    scheme: &str,
    is_loopback: bool,
    allow_loopback_http: bool,
) -> Result<(), ProviderError> {
    match scheme {
        "https" if is_loopback && !allow_loopback_http => Err(ProviderError::SsrfRejected {
            reason: "loopback hosts are disallowed unless explicitly enabled".to_owned(),
        }),
        "https" => Ok(()),
        "http" if allow_loopback_http && is_loopback => Ok(()),
        "http" => Err(ProviderError::SsrfRejected {
            reason: "plaintext HTTP is only permitted for explicit loopback test endpoints"
                .to_owned(),
        }),
        other => Err(ProviderError::SsrfRejected {
            reason: format!("disallowed URL scheme '{other}'"),
        }),
    }
}

fn host_is_loopback(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(domain) => domain
            .trim_end_matches('.')
            .eq_ignore_ascii_case("localhost"),
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => {
            ip.is_loopback() || ip.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
    }
}

fn validate_host_safety(host: &Host<&str>, allow_loopback: bool) -> Result<(), ProviderError> {
    match host {
        Host::Ipv4(ip) => validate_ipv4(*ip, allow_loopback),
        Host::Ipv6(ip) => validate_ipv6(*ip, allow_loopback),
        Host::Domain(domain) => validate_domain(domain, allow_loopback),
    }
}

fn validate_domain(domain: &str, allow_loopback: bool) -> Result<(), ProviderError> {
    let lower = domain.trim_end_matches('.').to_ascii_lowercase();
    if lower.is_empty() {
        return Err(ProviderError::SsrfRejected {
            reason: "empty hostname".to_owned(),
        });
    }
    if is_internal_or_metadata_host(&lower) {
        return Err(ProviderError::SsrfRejected {
            reason: "internal or cloud metadata hostname is disallowed".to_owned(),
        });
    }
    if lower == "localhost" && !allow_loopback {
        return Err(ProviderError::SsrfRejected {
            reason: "localhost is disallowed unless explicitly enabled".to_owned(),
        });
    }
    if lower.parse::<IpAddr>().is_ok() {
        return Err(ProviderError::SsrfRejected {
            reason: "ambiguous numeric hostname rejected".to_owned(),
        });
    }
    Ok(())
}

fn is_internal_or_metadata_host(lower: &str) -> bool {
    let has_internal_tld = lower
        .rsplit('.')
        .next()
        .is_some_and(|tld| tld == "internal" || tld == "local");
    lower == "metadata.google.internal" || lower == "metadata" || has_internal_tld
}

const fn is_cgnat_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    octets[0] == 100 && (octets[1] & 0xC0) == 64
}

const fn is_non_public_ipv4(ip: Ipv4Addr) -> bool {
    let private_or_local = ip.is_private() || ip.is_link_local() || ip.is_unspecified();
    let special = ip.is_broadcast() || ip.is_multicast() || ip.is_documentation();
    private_or_local || special || is_cgnat_ipv4(ip)
}

fn validate_ipv4(ip: Ipv4Addr, allow_loopback: bool) -> Result<(), ProviderError> {
    if ip.is_loopback() {
        return if allow_loopback {
            Ok(())
        } else {
            Err(ProviderError::SsrfRejected {
                reason: "loopback IPv4 address is disallowed".to_owned(),
            })
        };
    }
    if is_non_public_ipv4(ip) {
        return Err(ProviderError::SsrfRejected {
            reason: "non-public IPv4 address rejected by SSRF guard".to_owned(),
        });
    }
    Ok(())
}

fn validate_ipv6(ip: Ipv6Addr, allow_loopback: bool) -> Result<(), ProviderError> {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return validate_ipv4(mapped, allow_loopback);
    }
    if ip.is_loopback() {
        return if allow_loopback {
            Ok(())
        } else {
            Err(ProviderError::SsrfRejected {
                reason: "loopback IPv6 address is disallowed".to_owned(),
            })
        };
    }
    let is_ula_or_link_local =
        (ip.segments()[0] & 0xFE00) == 0xFC00 || (ip.segments()[0] & 0xFFC0) == 0xFE80;
    if ip.is_unspecified() || ip.is_multicast() || is_ula_or_link_local {
        return Err(ProviderError::SsrfRejected {
            reason: "non-public IPv6 address rejected by SSRF guard".to_owned(),
        });
    }
    Ok(())
}
