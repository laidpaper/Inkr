//! Pages the browser draws itself (history, bookmarks, …) instead of loading from the web. A tab
//! showing one has an `inkr://` address and no web page behind it.

pub const INTERNAL_SCHEME: &str = "inkr://";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InternalPage {
    History,
    Bookmarks,
    ClearData,
    Extensions,
    Downloads,
    Settings,
}

impl InternalPage {
    pub const ALL: [InternalPage; 6] = [
        InternalPage::History,
        InternalPage::Bookmarks,
        InternalPage::ClearData,
        InternalPage::Extensions,
        InternalPage::Downloads,
        InternalPage::Settings,
    ];

    pub fn url(self) -> &'static str {
        match self {
            InternalPage::History => "inkr://history",
            InternalPage::Bookmarks => "inkr://bookmarks",
            InternalPage::ClearData => "inkr://clear-data",
            InternalPage::Extensions => "inkr://extensions",
            InternalPage::Downloads => "inkr://downloads",
            InternalPage::Settings => "inkr://settings",
        }
    }

    /// What the tab is called.
    pub fn title(self) -> &'static str {
        match self {
            InternalPage::History => "History",
            InternalPage::Bookmarks => "Bookmarks",
            InternalPage::ClearData => "Clear browsing data",
            InternalPage::Extensions => "Extensions",
            InternalPage::Downloads => "Downloads",
            InternalPage::Settings => "Settings",
        }
    }
}

/// The internal page an address names, if it names one (`inkr://history`, any case, with or
/// without a trailing slash or a query).
pub fn internal_page(url: &str) -> Option<InternalPage> {
    let lower = url.trim().to_ascii_lowercase();
    let rest = lower.strip_prefix(INTERNAL_SCHEME)?;
    let name = rest.split(['/', '?', '#']).next().unwrap_or_default();
    InternalPage::ALL
        .into_iter()
        .find(|p| p.url().strip_prefix(INTERNAL_SCHEME) == Some(name))
}

/// Whether `url` is one of ours (even one that does not exist, so it is never sent to the web).
pub fn is_internal_url(url: &str) -> bool {
    url.trim()
        .get(..INTERNAL_SCHEME.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(INTERNAL_SCHEME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_name_their_page() {
        for (url, page) in [
            ("inkr://history", Some(InternalPage::History)),
            ("INKR://History/", Some(InternalPage::History)),
            ("  inkr://bookmarks?x=1", Some(InternalPage::Bookmarks)),
            ("inkr://bookmarks#top", Some(InternalPage::Bookmarks)),
            ("inkr://nothing", None),
            ("inkr://", None),
            ("inkr://hist", None),
            ("https://history", None),
            ("history", None),
        ] {
            assert_eq!(internal_page(url), page, "{url:?}");
        }
    }

    #[test]
    fn every_page_is_found_by_its_own_address() {
        for page in InternalPage::ALL {
            assert_eq!(internal_page(page.url()), Some(page));
            assert!(is_internal_url(page.url()));
            assert!(!page.title().is_empty());
        }
    }

    #[test]
    fn unknown_inkr_addresses_are_still_ours() {
        assert!(is_internal_url("inkr://whatever"));
        assert!(is_internal_url("INKR://x"));
        assert!(!is_internal_url("https://inkr.test"));
        assert!(!is_internal_url("inkr:/"));
        assert!(!is_internal_url(""));
    }
}
