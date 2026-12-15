//! Keeps other websites out of the daemon.
//!
//! The daemon has no login: anything that can reach it can read rounds, hear
//! transcripts and answer for the user, and those answers reach a coding agent
//! as decisions. Two checks keep that to the user's own pages:
//!
//! * **Host allowlist.** Only loopback names (`localhost`, `*.localhost`,
//!   `127.0.0.1`, `::1`) and hostnames the user configured are served. This
//!   stops DNS rebinding, where a site points its own name at 127.0.0.1.
//! * **Same origin.** A request that carries an `Origin` (every browser
//!   WebSocket and cross-site `fetch` does) must come from the origin it is
//!   addressed to. Browsers do not apply CORS to WebSockets, so this is the only
//!   thing stopping a page from opening `/ws`.

use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct HostGuard {
    extra_hosts: Vec<String>,
}

impl HostGuard {
    pub fn new(extra_hosts: &[String]) -> Arc<Self> {
        Arc::new(Self {
            extra_hosts: extra_hosts
                .iter()
                .map(|h| h.trim().trim_end_matches('.').to_ascii_lowercase())
                .filter(|h| !h.is_empty())
                .collect(),
        })
    }

    fn host_allowed(&self, host_header: &str) -> bool {
        let Some(name) = hostname(host_header) else {
            return false;
        };
        is_loopback_name(&name) || self.extra_hosts.iter().any(|h| *h == name)
    }
}

/// Lower-cased hostname of a `Host` header value, without port or IPv6 brackets.
fn hostname(host_header: &str) -> Option<String> {
    let h = host_header.trim().to_ascii_lowercase();
    if h.is_empty() {
        return None;
    }
    let name = if let Some(rest) = h.strip_prefix('[') {
        let end = rest.find(']')?;
        let after = &rest[end + 1..];
        if !(after.is_empty() || is_port_suffix(after)) {
            return None;
        }
        rest[..end].to_string()
    } else {
        match h.rsplit_once(':') {
            Some((name, port)) if is_port_suffix(&format!(":{port}")) => name.to_string(),
            Some(_) => return None,
            None => h,
        }
    };
    let name = name.trim_end_matches('.').to_string();
    (!name.is_empty()).then_some(name)
}

fn is_port_suffix(s: &str) -> bool {
    s.strip_prefix(':')
        .is_some_and(|p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()))
}

fn is_loopback_name(name: &str) -> bool {
    name == "localhost" || name.ends_with(".localhost") || name == "127.0.0.1" || name == "::1"
}

/// Whether an `Origin` header names the same scheme-less authority as `Host`.
fn same_origin(origin: &str, host_header: &str) -> bool {
    let Some((scheme, authority)) = origin.trim().split_once("://") else {
        return false;
    };
    if !matches!(scheme, "http" | "https") || authority.contains('/') {
        return false;
    }
    authority.eq_ignore_ascii_case(host_header.trim())
}

pub async fn check(State(guard): State<Arc<HostGuard>>, req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
        .or_else(|| req.uri().authority().map(|a| a.as_str().to_owned()));

    let Some(host) = host.filter(|h| guard.host_allowed(h)) else {
        tracing::warn!("refused request for a host that is not allowed");
        return (
            StatusCode::MISDIRECTED_REQUEST,
            "grill-with-voice does not answer to this hostname. Add it with --allow-host or allowed_hosts.",
        )
            .into_response();
    };

    if let Some(origin) = req.headers().get(header::ORIGIN) {
        let ok = origin.to_str().is_ok_and(|o| same_origin(o, &host));
        if !ok {
            tracing::warn!("refused cross-origin request");
            return (StatusCode::FORBIDDEN, "cross-origin requests are not allowed").into_response();
        }
    }

    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard(extra: &[&str]) -> Arc<HostGuard> {
        HostGuard::new(&extra.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn loopback_names_are_allowed_by_default() {
        let g = guard(&[]);
        for h in ["127.0.0.1:4190", "localhost:4190", "localhost", "[::1]:4190", "grill.localhost:4190"] {
            assert!(g.host_allowed(h), "{h}");
        }
    }

    #[test]
    fn other_names_are_refused_unless_configured() {
        let g = guard(&[]);
        for h in ["evil.example:4190", "127.0.0.1.evil.example", "localhost.evil.example", "", "a:b:c"] {
            assert!(!g.host_allowed(h), "{h}");
        }
        let g = guard(&["Local.Grill.Voice", "box.tail1234.ts.net."]);
        assert!(g.host_allowed("local.grill.voice"));
        assert!(g.host_allowed("box.tail1234.ts.net:8443"));
        assert!(!g.host_allowed("grill.voice"));
    }

    #[test]
    fn origin_must_match_host() {
        assert!(same_origin("http://127.0.0.1:4190", "127.0.0.1:4190"));
        assert!(same_origin("https://local.grill.voice", "local.grill.voice"));
        assert!(same_origin("https://box.tail1234.ts.net:8443", "box.tail1234.ts.net:8443"));
        assert!(!same_origin("https://evil.example", "127.0.0.1:4190"));
        assert!(!same_origin("http://127.0.0.1:4190", "localhost:4190"));
        assert!(!same_origin("null", "127.0.0.1:4190"));
        assert!(!same_origin("chrome-extension://abc", "abc"));
    }
}
