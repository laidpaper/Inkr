//! What the engine asks about a page's requests (ADR-007). The app implements [`PageFilter`]; the
//! engine calls it on the main thread, once per request.

/// What a request is for, as filter lists distinguish them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceKind {
    /// A document in a frame (the page's own document is never asked about).
    Subdocument,
    Stylesheet,
    Image,
    Media,
    Font,
    Script,
    Xhr,
    Fetch,
    WebSocket,
    Ping,
    CspReport,
    Other,
}

pub trait PageFilter {
    /// Whether the request for `url`, made by the page at `page_url`, should be refused.
    fn should_block(&self, url: &str, page_url: &str, kind: ResourceKind) -> bool;

    /// A script that has to run in a new document of `page_url` before any of the page's own
    /// (the filter lists' scriptlets).
    fn document_script(&self, page_url: &str) -> Option<String>;

    /// A script to run in a new document of `page_url` that hides unwanted elements, and may
    /// report back what the document contains.
    fn cosmetic_script(&self, page_url: &str) -> Option<String>;

    /// A message (JSON) sent by a script in the page at `page_url`: the script to run in answer.
    /// Anything the page sends on its own arrives here too.
    fn page_message(&self, page_url: &str, json: &str) -> Option<String>;

    /// The address to load instead of `url` when navigating (tracking parameters removed).
    fn rewrite_navigation(&self, url: &str) -> Option<String>;
}
