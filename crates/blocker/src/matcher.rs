//! A compiled set of filter lists and the questions asked of it.

use adblock::{
    lists::{FilterSet, ParseOptions},
    request::Request,
    Engine,
};
use inkr_core::ResourceKind;

pub struct Matcher {
    engine: Engine,
}

fn request_type(kind: ResourceKind) -> &'static str {
    match kind {
        ResourceKind::Subdocument => "subdocument",
        ResourceKind::Stylesheet => "stylesheet",
        ResourceKind::Image => "image",
        ResourceKind::Media => "media",
        ResourceKind::Font => "font",
        ResourceKind::Script => "script",
        ResourceKind::Xhr => "xmlhttprequest",
        ResourceKind::Fetch => "fetch",
        ResourceKind::WebSocket => "websocket",
        ResourceKind::Ping => "ping",
        ResourceKind::CspReport => "csp_report",
        ResourceKind::Other => "other",
    }
}

impl Matcher {
    /// Compiles the text of the filter lists. Slow (call it off the main thread).
    pub fn compile<'a>(lists: impl IntoIterator<Item = &'a str>) -> Self {
        let mut set = FilterSet::new(false);
        for text in lists {
            set.add_filter_list(text.to_owned(), ParseOptions::default());
        }
        Self {
            engine: Engine::new_with_filter_set(set),
        }
    }

    /// The binary form, for the cache.
    pub fn serialize(&self) -> Vec<u8> {
        self.engine.serialize()
    }

    /// Reads back what [`Matcher::serialize`] wrote. `None` for damaged data or another version's
    /// format: compile again then.
    pub fn deserialize(data: &[u8]) -> Option<Self> {
        let mut engine = Engine::default();
        match engine.deserialize(data) {
            Ok(()) => Some(Self { engine }),
            Err(e) => {
                tracing::warn!(error = ?e, "the cached filter engine cannot be read");
                None
            }
        }
    }

    pub fn should_block(&self, url: &str, page_url: &str, kind: ResourceKind) -> bool {
        // Only requests that go to the network; `data:`, `blob:` and our own pages are not.
        if !is_network_url(url) {
            return false;
        }
        match Request::new(url, page_url, request_type(kind), "get") {
            Ok(request) => self.engine.check_network_request(&request).should_block(),
            Err(e) => {
                tracing::debug!(error = %e, "a request the filters cannot read");
                false
            }
        }
    }

    /// The CSS that hides what the lists say to hide on `page_url`, or `None` if nothing does. One
    /// rule per selector, so a selector the page's engine cannot read spoils only itself.
    pub fn cosmetic_css(&self, page_url: &str) -> Option<String> {
        if !is_network_url(page_url) {
            return None;
        }
        let mut selectors: Vec<String> = self
            .engine
            .url_cosmetic_resources(page_url)
            .hide_selectors
            .into_iter()
            .collect();
        if selectors.is_empty() {
            return None;
        }
        selectors.sort_unstable();
        Some(
            selectors
                .iter()
                .map(|s| format!("{s}{{display:none!important}}\n"))
                .collect(),
        )
    }
}

fn is_network_url(url: &str) -> bool {
    ["http://", "https://", "ws://", "wss://"]
        .iter()
        .any(|scheme| {
            url.get(..scheme.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
        })
}

/// A script that adds `css` to the document it runs in.
pub fn style_script(css: &str) -> String {
    // A JSON string is a JavaScript string literal.
    let literal = serde_json::Value::from(css).to_string();
    format!(
        "(()=>{{const s=document.createElement('style');s.textContent={literal};\
         (document.head||document.documentElement).appendChild(s);}})();"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "\
! a comment
||ads.test^
/banner/*$image
||tracker.test^$third-party
@@||ads.test/allowed.js
example.test##.ad-box
example.test##div[id=\"promo\"]
other.test##.elsewhere
";

    fn matcher() -> Matcher {
        Matcher::compile([LIST])
    }

    #[test]
    fn requests_are_matched_by_rule_type_and_party() {
        let m = matcher();
        let page = "https://example.test/article";
        for (url, kind, blocked) in [
            ("https://ads.test/x.js", ResourceKind::Script, true),
            ("https://ads.test/allowed.js", ResourceKind::Script, false),
            ("https://cdn.test/banner/1.png", ResourceKind::Image, true),
            ("https://cdn.test/banner/1.js", ResourceKind::Script, false),
            ("https://tracker.test/p", ResourceKind::Ping, true),
            ("https://cdn.test/app.js", ResourceKind::Script, false),
            ("data:text/plain,ads.test", ResourceKind::Other, false),
        ] {
            assert_eq!(m.should_block(url, page, kind), blocked, "{url}");
        }
        // `$third-party`: the tracker may talk to itself.
        assert!(!m.should_block(
            "https://tracker.test/p",
            "https://tracker.test/",
            ResourceKind::Ping
        ));
    }

    #[test]
    fn cosmetic_rules_apply_to_their_site_only() {
        let m = matcher();
        let css = m.cosmetic_css("https://example.test/a").expect("css");
        assert!(css.contains(".ad-box{display:none!important}"), "{css}");
        assert!(css.contains("div[id=\"promo\"]{display:none!important}"));
        assert!(!css.contains(".elsewhere"));
        assert_eq!(m.cosmetic_css("https://nothing.test/"), None);
        assert_eq!(m.cosmetic_css("about:blank"), None);
    }

    #[test]
    fn the_cached_form_matches_like_the_original() {
        let bytes = matcher().serialize();
        let m = Matcher::deserialize(&bytes).expect("read back");
        assert!(m.should_block(
            "https://ads.test/x.js",
            "https://example.test/",
            ResourceKind::Script
        ));
        assert!(m.cosmetic_css("https://example.test/").is_some());
        assert!(Matcher::deserialize(b"not an engine").is_none());
        assert!(Matcher::deserialize(&bytes[..bytes.len() / 2]).is_none());
    }

    #[test]
    fn the_style_script_quotes_the_css() {
        let script = style_script("a[href=\"x\"]{}\n'</script>");
        assert!(script.contains(r#"s.textContent="a[href=\"x\"]{}\n'</script>";"#));
    }
}
