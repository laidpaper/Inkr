//! Turns what the user typed in the omnibox into a URL to navigate to.

use std::net::{Ipv4Addr, Ipv6Addr};

/// Default search engine; `{}` is replaced by the percent-encoded query.
pub const DEFAULT_SEARCH_TEMPLATE: &str = "https://duckduckgo.com/?q={}";

/// Resolves omnibox text to a URL:
/// - known scheme (`http(s)://`, `file:`, `about:`, `edge:`) → unchanged
/// - looks like a host (`foo.com`, `localhost:3000`, IPv4/IPv6, optional path) → `https://`
///   (`http://` for localhost and IP addresses)
/// - anything else → a search URL built from `search_template`.
///
/// Empty or whitespace-only input yields an empty string; callers should not navigate.
pub fn resolve(text: &str, search_template: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return String::new();
    }
    if has_known_scheme(text) {
        return text.to_owned();
    }
    if !text.contains(char::is_whitespace) {
        if let Some(scheme) = scheme_for_host_like(text) {
            return format!("{scheme}://{text}");
        }
    }
    search_url(text, search_template)
}

/// Splits a URL for the unfocused omnibox into `(host, rest)`: `https://` and a lone trailing `/`
/// are dropped, the host is shown in full-strength text and `rest` (path, query) dimmed.
/// Other schemes keep their text and are all "host". `None` for an empty or blank page, where the
/// omnibox shows its placeholder instead.
pub fn display_parts(url: &str) -> Option<(String, String)> {
    let url = url.trim();
    if url.is_empty() || url.eq_ignore_ascii_case("about:blank") {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    let (prefix, rest) = if lower.starts_with("https://") {
        ("", &url["https://".len()..])
    } else if lower.starts_with("http://") {
        ("http://", &url["http://".len()..])
    } else {
        return Some((url.to_owned(), String::new()));
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, tail) = rest.split_at(end);
    let tail = if tail == "/" { "" } else { tail };
    Some((format!("{prefix}{host}"), tail.to_owned()))
}

/// Whether a visit to `url` belongs in the history: web pages and local files, not the blank page,
/// internal pages, `view-source:`, `data:` and the like.
pub fn is_recordable(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    ["http://", "https://", "file://"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
}

/// The host name of a web address, lower case, without credentials or port (`None` for anything
/// that is not `http(s)` or has no host). Zoom is remembered per host.
pub fn host_of(url: &str) -> Option<String> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_and_port = authority.rsplit('@').next().unwrap_or_default();
    let host = if let Some(v6) = host_and_port.strip_prefix('[') {
        v6.split(']').next().unwrap_or_default()
    } else {
        host_and_port.split(':').next().unwrap_or_default()
    };
    (!host.is_empty()).then(|| host.to_owned())
}

/// Query parameters that only serve to follow the user from where the link was.
fn is_tracking_param(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("utm_")
        || matches!(
            name.as_str(),
            "fbclid" | "gclid" | "dclid" | "msclkid" | "mc_eid" | "igshid"
        )
}

/// `url` without its tracking parameters, or `None` if it has none (or is not a web address).
/// Everything else stays exactly as written.
pub fn strip_tracking_params(url: &str) -> Option<String> {
    host_of(url)?;
    let (before, fragment) = match url.find('#') {
        Some(at) => url.split_at(at),
        None => (url, ""),
    };
    let (base, query) = before.split_once('?')?;
    let all: Vec<&str> = query.split('&').collect();
    let kept: Vec<&str> = all
        .iter()
        .copied()
        .filter(|pair| !is_tracking_param(pair.split('=').next().unwrap_or_default()))
        .collect();
    if kept.len() == all.len() {
        return None;
    }
    let mark = if kept.is_empty() { "" } else { "?" };
    Some(format!("{base}{mark}{}{fragment}", kept.join("&")))
}

fn has_known_scheme(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file:")
        || lower.starts_with("about:")
        || lower.starts_with("edge:")
        || lower.starts_with("view-source:")
        || lower.starts_with("inkr:")
}

/// The address that shows the source of `url`, for pages that have one.
pub fn view_source_url(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    ["http://", "https://", "file:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
        .then(|| format!("view-source:{url}"))
}

/// `Some("http" | "https")` if `text` (no whitespace) looks like `host[:port][/path…]`.
fn scheme_for_host_like(text: &str) -> Option<&'static str> {
    let end = text.find(['/', '?', '#']).unwrap_or(text.len());
    let authority = &text[..end];

    if let Some(rest) = authority.strip_prefix('[') {
        // [v6] or [v6]:port
        let (v6, after) = rest.split_once(']')?;
        v6.parse::<Ipv6Addr>().ok()?;
        if !after.is_empty() && !is_port(after.strip_prefix(':')?) {
            return None;
        }
        return Some("http");
    }

    let host = match authority.rsplit_once(':') {
        Some((host, port)) if is_port(port) => host,
        Some(_) => return None, // `foo:bar`: unknown scheme-like text
        None => authority,
    };

    if host.eq_ignore_ascii_case("localhost") || host.parse::<Ipv4Addr>().is_ok() {
        return Some("http");
    }
    is_domain(host).then_some("https")
}

fn is_port(s: &str) -> bool {
    !s.is_empty() && s.len() <= 5 && s.bytes().all(|b| b.is_ascii_digit())
}

/// At least two labels of letters/digits/hyphens; the TLD is alphabetic (>= 2 chars) or punycode.
fn is_domain(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let label_ok = |l: &str| {
        !l.is_empty()
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.chars().all(|c| c.is_alphanumeric() || c == '-')
    };
    if !labels.iter().all(|l| label_ok(l)) {
        return false;
    }
    let tld = labels[labels.len() - 1];
    tld.starts_with("xn--") || (tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic))
}

fn search_url(query: &str, template: &str) -> String {
    let encoded = percent_encode(query);
    if template.contains("{}") {
        template.replace("{}", &encoded)
    } else {
        format!("{template}{encoded}")
    }
}

/// Query-string encoding: unreserved characters pass through, space becomes `+`, the rest `%XX`.
fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = DEFAULT_SEARCH_TEMPLATE;

    #[test]
    fn tracking_parameters_are_removed_and_nothing_else() {
        for (url, clean) in [
            ("https://a.test/p?utm_source=x", Some("https://a.test/p")),
            (
                "https://a.test/p?id=1&utm_medium=y&q=a%20b&FBCLID=z#part",
                Some("https://a.test/p?id=1&q=a%20b#part"),
            ),
            ("http://a.test/?gclid=1&x", Some("http://a.test/?x")),
            ("https://a.test/p?id=1", None),
            ("https://a.test/p#utm_source=x", None),
            ("https://a.test/p?futm_source=x", None),
            ("file:///c:/a?utm_source=x", None),
            ("about:blank", None),
        ] {
            assert_eq!(strip_tracking_params(url).as_deref(), clean, "{url}");
        }
    }

    #[test]
    fn view_source_only_for_pages_with_a_source() {
        for (url, expected) in [
            ("https://a.test/x", Some("view-source:https://a.test/x")),
            ("HTTP://a.test", Some("view-source:HTTP://a.test")),
            ("file:///C:/a.html", Some("view-source:file:///C:/a.html")),
            ("about:blank", None),
            ("view-source:https://a.test", None),
            ("", None),
        ] {
            assert_eq!(view_source_url(url).as_deref(), expected, "{url:?}");
        }
        assert_eq!(
            resolve("view-source:https://a.test", DEFAULT_SEARCH_TEMPLATE),
            "view-source:https://a.test"
        );
    }

    #[test]
    fn only_web_pages_and_files_are_recorded() {
        for (url, ok) in [
            ("https://a.test/x", true),
            ("HTTP://a.test", true),
            ("file:///C:/a.html", true),
            ("about:blank", false),
            ("edge://settings", false),
            ("view-source:https://a.test", false),
            ("data:text/html,hi", false),
            ("inkr://history", false),
            ("javascript:alert(1)", false),
            ("", false),
        ] {
            assert_eq!(is_recordable(url), ok, "{url:?}");
        }
    }

    #[test]
    fn hosts() {
        for (url, host) in [
            (
                "https://www.Example.com/path?q=1#x",
                Some("www.example.com"),
            ),
            ("http://localhost:3000/", Some("localhost")),
            ("https://user:pw@a.test:8443/x", Some("a.test")),
            ("http://[::1]:8080/", Some("::1")),
            ("https://a.test", Some("a.test")),
            ("https://a.test?x=1", Some("a.test")),
            ("file:///C:/a.html", None),
            ("about:blank", None),
            ("inkr://history", None),
            ("https://", None),
            ("not a url", None),
        ] {
            assert_eq!(host_of(url).as_deref(), host, "{url:?}");
        }
    }

    #[test]
    fn internal_addresses_are_not_searched_for() {
        assert_eq!(
            resolve("inkr://history", DEFAULT_SEARCH_TEMPLATE),
            "inkr://history"
        );
    }

    #[test]
    fn resolve_table() {
        let cases: &[(&str, &str)] = &[
            // empty
            ("", ""),
            ("   ", ""),
            // known schemes pass through (trimmed)
            ("https://example.com", "https://example.com"),
            ("  http://example.com/a?b=1  ", "http://example.com/a?b=1"),
            ("HTTPS://Example.com", "HTTPS://Example.com"),
            ("file:///C:/x.html", "file:///C:/x.html"),
            ("about:blank", "about:blank"),
            ("edge://settings", "edge://settings"),
            // hosts get https
            ("rust-lang.org", "https://rust-lang.org"),
            ("foo.com", "https://foo.com"),
            ("www.rust-lang.org/learn", "https://www.rust-lang.org/learn"),
            ("rust-lang.org/learn", "https://rust-lang.org/learn"),
            ("example.com?q=1#frag", "https://example.com?q=1#frag"),
            ("foo.com:8080/x", "https://foo.com:8080/x"),
            ("sub.domain.co.uk", "https://sub.domain.co.uk"),
            ("bücher.de", "https://bücher.de"),
            // localhost and IPs get http
            ("localhost", "http://localhost"),
            ("localhost:8080", "http://localhost:8080"),
            ("LOCALHOST:3000/app", "http://LOCALHOST:3000/app"),
            ("192.168.1.1", "http://192.168.1.1"),
            ("192.168.1.1:8080/admin", "http://192.168.1.1:8080/admin"),
            ("[::1]", "http://[::1]"),
            ("[::1]:8080/x", "http://[::1]:8080/x"),
            // everything else searches
            ("what is rust", "https://duckduckgo.com/?q=what+is+rust"),
            ("gpui framework", "https://duckduckgo.com/?q=gpui+framework"),
            ("rust", "https://duckduckgo.com/?q=rust"),
            ("foo.c", "https://duckduckgo.com/?q=foo.c"),
            ("1.2.3", "https://duckduckgo.com/?q=1.2.3"),
            ("999.1.1.1", "https://duckduckgo.com/?q=999.1.1.1"),
            ("-bad.com", "https://duckduckgo.com/?q=-bad.com"),
            ("foo:bar", "https://duckduckgo.com/?q=foo%3Abar"),
            ("a..b.com", "https://duckduckgo.com/?q=a..b.com"),
            ("[nothex]", "https://duckduckgo.com/?q=%5Bnothex%5D"),
            (
                "rust.org is great",
                "https://duckduckgo.com/?q=rust.org+is+great",
            ),
            (
                "c++ & rust?",
                "https://duckduckgo.com/?q=c%2B%2B+%26+rust%3F",
            ),
            ("café", "https://duckduckgo.com/?q=caf%C3%A9"),
        ];
        for (input, expected) in cases {
            assert_eq!(resolve(input, T), *expected, "input: {input:?}");
        }
    }

    #[test]
    fn custom_search_template() {
        assert_eq!(
            resolve("hello world", "https://www.google.com/search?q={}&hl=en"),
            "https://www.google.com/search?q=hello+world&hl=en"
        );
        // Template without a placeholder: the query is appended.
        assert_eq!(
            resolve("x y", "https://s.test/?q="),
            "https://s.test/?q=x+y"
        );
    }

    #[test]
    fn percent_encode_edge_cases() {
        assert_eq!(percent_encode("a b"), "a+b");
        assert_eq!(percent_encode("~-_."), "~-_.");
        assert_eq!(percent_encode("100%"), "100%25");
        assert_eq!(percent_encode(""), "");
    }

    #[test]
    fn display_parts_table() {
        let cases: &[(&str, Option<(&str, &str)>)] = &[
            ("", None),
            ("   ", None),
            ("about:blank", None),
            (
                "https://www.rust-lang.org/learn/get-started",
                Some(("www.rust-lang.org", "/learn/get-started")),
            ),
            ("https://example.com/", Some(("example.com", ""))),
            ("https://example.com", Some(("example.com", ""))),
            ("https://example.com/?q=1", Some(("example.com", "/?q=1"))),
            ("https://example.com?q=1", Some(("example.com", "?q=1"))),
            ("https://example.com/a/", Some(("example.com", "/a/"))),
            ("HTTPS://Example.com/x", Some(("Example.com", "/x"))),
            (
                "http://localhost:3000/a",
                Some(("http://localhost:3000", "/a")),
            ),
            ("http://192.168.1.1", Some(("http://192.168.1.1", ""))),
            ("file:///C:/x.html", Some(("file:///C:/x.html", ""))),
            ("edge://settings", Some(("edge://settings", ""))),
        ];
        for (input, expected) in cases {
            let got = display_parts(input);
            let expected = expected.map(|(h, r)| (h.to_owned(), r.to_owned()));
            assert_eq!(got, expected, "input: {input:?}");
        }
    }
}
