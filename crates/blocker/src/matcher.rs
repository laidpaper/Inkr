//! A compiled set of filter lists and the questions asked of it.

use adblock::{
    lists::{FilterSet, ParseOptions},
    request::Request,
    resources::Resource,
    Engine,
};
use inkr_core::{url_input::host_of, ResourceKind};

use crate::preprocess::apply_conditions;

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
            set.add_filter_list(apply_conditions(text), ParseOptions::default());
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

    /// Gives the engine the scripts that `##+js(…)` rules name (a JSON array in `adblock`'s
    /// format). Returns how many there are.
    pub fn use_resources(&mut self, json: &[u8]) -> Result<usize, serde_json::Error> {
        let resources: Vec<Resource> = serde_json::from_slice(json)?;
        let count = resources.len();
        self.engine.use_resources(resources);
        Ok(count)
    }

    /// The scriptlets the lists ask for on `page_url`, as one script that does nothing anywhere
    /// else. It has to run before the page's own scripts.
    pub fn scriptlet_script(&self, page_url: &str) -> Option<String> {
        if !is_web_page(page_url) {
            return None;
        }
        let scriptlets = self.engine.url_cosmetic_resources(page_url).injected_script;
        if scriptlets.is_empty() {
            return None;
        }
        let host = serde_json::Value::from(host_of(page_url)?).to_string();
        Some(format!(
            "(()=>{{if(location.hostname.replace(/^\\[|\\]$/g,'')!=={host})return;\n\
             const scriptletGlobals={{}};\n{scriptlets}\n}})();"
        ))
    }

    /// What a new document of `page_url` is given: a style hiding what the lists name for the
    /// site, and (unless the lists say not to) the script that collects class names and ids for
    /// the rules that apply anywhere.
    pub fn cosmetic_script(&self, page_url: &str) -> Option<String> {
        if !is_web_page(page_url) {
            return None;
        }
        let resources = self.engine.url_cosmetic_resources(page_url);
        let mut script = style_for(resources.hide_selectors)
            .map(|css| style_script(&css))
            .unwrap_or_default();
        if !resources.generichide {
            script.push_str(COLLECTOR);
        }
        (!script.is_empty()).then_some(script)
    }

    /// Answers the collector: a style for the generic rules that the reported names bring into
    /// play on `page_url`. `None` for anything else.
    pub fn answer(&self, page_url: &str, message: &str) -> Option<String> {
        if !is_web_page(page_url) {
            return None;
        }
        let (classes, ids) = reported_names(message)?;
        let resources = self.engine.url_cosmetic_resources(page_url);
        if resources.generichide {
            return None;
        }
        let selectors =
            self.engine
                .hidden_class_id_selectors(&classes, &ids, &resources.exceptions);
        style_for(selectors).map(|css| style_script(&css))
    }
}

const COLLECTOR: &str = include_str!("collector.js");

/// Longest message read; anything bigger is not from the collector.
const MAX_MESSAGE: usize = 1 << 20;

/// The class names and ids of a collector message.
fn reported_names(message: &str) -> Option<(Vec<String>, Vec<String>)> {
    if message.len() > MAX_MESSAGE {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(message).ok()?;
    if value.get("inkr")?.as_str()? != "hide" {
        return None;
    }
    let names = |key: &str| -> Vec<String> {
        value
            .get(key)
            .and_then(|list| list.as_array())
            .into_iter()
            .flatten()
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect()
    };
    Some((names("classes"), names("ids")))
}

/// One rule per selector, so a selector the page's engine cannot read spoils only itself.
fn style_for(selectors: impl IntoIterator<Item = String>) -> Option<String> {
    let mut selectors: Vec<String> = selectors.into_iter().collect();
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

fn is_web_page(url: &str) -> bool {
    host_of(url).is_some()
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
        let script = m.cosmetic_script("https://example.test/a").expect("script");
        assert!(
            script.contains(".ad-box{display:none!important}"),
            "{script}"
        );
        assert!(script.contains(r#"div[id=\"promo\"]{display:none!important}"#));
        assert!(!script.contains(".elsewhere"));
        // A site without rules of its own still reports its names, for the generic ones.
        let other = m
            .cosmetic_script("https://nothing.test/")
            .expect("collector");
        assert_eq!(other, COLLECTOR);
        assert_eq!(m.cosmetic_script("about:blank"), None);
    }

    #[test]
    fn generic_rules_answer_the_names_a_page_reports() {
        let m = Matcher::compile([
            "##.generic-ad\n###generic-banner\n##.excused\nfine.test#@#.excused\n\
             @@||quiet.test^$generichide",
        ]);
        let message =
            r#"{"inkr":"hide","classes":["generic-ad","excused","x"],"ids":["generic-banner"]}"#;
        let answer = m.answer("https://a.test/", message).expect("style");
        for selector in [".generic-ad", "#generic-banner", ".excused"] {
            assert!(
                answer.contains(&format!("{selector}{{display:none")),
                "{answer}"
            );
        }
        let fine = m.answer("https://fine.test/", message).expect("style");
        assert!(!fine.contains(".excused"), "{fine}");
        assert_eq!(m.answer("https://quiet.test/", message), None);
        assert_eq!(m.cosmetic_script("https://quiet.test/"), None);
        for not_ours in [
            "null",
            "\"hide\"",
            "{}",
            r#"{"inkr":"other","classes":["generic-ad"]}"#,
            r#"{"inkr":"hide","classes":"generic-ad"}"#,
            "not json",
        ] {
            assert_eq!(m.answer("https://a.test/", not_ours), None, "{not_ours}");
        }
    }

    #[test]
    fn scriptlets_come_from_the_resources_and_stay_on_their_site() {
        let mut m = Matcher::compile(["example.test##+js(set-flag, hello)"]);
        let page = "https://example.test/";
        assert_eq!(m.scriptlet_script(page), None, "no resources yet");
        // `function setFlag(name){window[name]=1}`
        let resources =
            br#"[{"name":"set-flag.js","aliases":[],"kind":{"mime":"application/javascript"},
            "content":"ZnVuY3Rpb24gc2V0RmxhZyhuYW1lKXt3aW5kb3dbbmFtZV09MX0="}]"#;
        assert_eq!(m.use_resources(resources).expect("read"), 1);
        let script = m.scriptlet_script(page).expect("scriptlet");
        assert!(script.contains("function setFlag(name)"), "{script}");
        assert!(script.contains(r#"setFlag("hello")"#), "{script}");
        assert!(script.contains(r#"!=="example.test")return;"#));
        assert_eq!(m.scriptlet_script("https://other.test/"), None);
        assert!(m.use_resources(b"{").is_err());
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
        assert!(m
            .cosmetic_script("https://example.test/")
            .is_some_and(|s| s.contains(".ad-box")));
        assert!(Matcher::deserialize(b"not an engine").is_none());
        assert!(Matcher::deserialize(&bytes[..bytes.len() / 2]).is_none());
    }

    #[test]
    fn the_style_script_quotes_the_css() {
        let script = style_script("a[href=\"x\"]{}\n'</script>");
        assert!(script.contains(r#"s.textContent="a[href=\"x\"]{}\n'</script>";"#));
    }
}
