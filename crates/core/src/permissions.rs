//! Site permissions (ADR-011): what a page may ask for, and for which site an answer holds.

/// The number the engine gives a request for permission; unique in this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RequestId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PermissionKind {
    Camera,
    Microphone,
    Location,
    Notifications,
    ClipboardRead,
    MultipleDownloads,
    Sensors,
    FileEditing,
    LocalFonts,
    Midi,
    WindowPlacement,
    /// Opening new windows without being clicked. Never asked by the engine: the app keeps it.
    Popups,
}

impl PermissionKind {
    pub const ALL: [PermissionKind; 12] = [
        PermissionKind::Camera,
        PermissionKind::Microphone,
        PermissionKind::Location,
        PermissionKind::Notifications,
        PermissionKind::ClipboardRead,
        PermissionKind::MultipleDownloads,
        PermissionKind::Sensors,
        PermissionKind::FileEditing,
        PermissionKind::LocalFonts,
        PermissionKind::Midi,
        PermissionKind::WindowPlacement,
        PermissionKind::Popups,
    ];

    /// The word kept in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            PermissionKind::Camera => "camera",
            PermissionKind::Microphone => "microphone",
            PermissionKind::Location => "location",
            PermissionKind::Notifications => "notifications",
            PermissionKind::ClipboardRead => "clipboard",
            PermissionKind::MultipleDownloads => "multiple-downloads",
            PermissionKind::Sensors => "sensors",
            PermissionKind::FileEditing => "file-editing",
            PermissionKind::LocalFonts => "fonts",
            PermissionKind::Midi => "midi",
            PermissionKind::WindowPlacement => "window-placement",
            PermissionKind::Popups => "popups",
        }
    }

    pub fn from_stored(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == word)
    }

    /// The name in the site menu.
    pub fn label(self) -> &'static str {
        match self {
            PermissionKind::Camera => "Camera",
            PermissionKind::Microphone => "Microphone",
            PermissionKind::Location => "Location",
            PermissionKind::Notifications => "Notifications",
            PermissionKind::ClipboardRead => "Clipboard",
            PermissionKind::MultipleDownloads => "Several downloads",
            PermissionKind::Sensors => "Sensors",
            PermissionKind::FileEditing => "File editing",
            PermissionKind::LocalFonts => "Local fonts",
            PermissionKind::Midi => "MIDI devices",
            PermissionKind::WindowPlacement => "Window placement",
            PermissionKind::Popups => "Popups",
        }
    }

    /// Completes "example.com wants to …".
    pub fn wish(self) -> &'static str {
        match self {
            PermissionKind::Camera => "use your camera",
            PermissionKind::Microphone => "use your microphone",
            PermissionKind::Location => "know your location",
            PermissionKind::Notifications => "send you notifications",
            PermissionKind::ClipboardRead => "read what you copied",
            PermissionKind::MultipleDownloads => "download several files",
            PermissionKind::Sensors => "use motion and light sensors",
            PermissionKind::FileEditing => "edit files on your computer",
            PermissionKind::LocalFonts => "see the fonts on your computer",
            PermissionKind::Midi => "control your MIDI devices",
            PermissionKind::WindowPlacement => "place windows on your screens",
            PermissionKind::Popups => "open new windows",
        }
    }
}

/// The origin an answer holds for: scheme, host and (unless it is the scheme's own) port, lower
/// case. `None` for anything that is not a web address.
pub fn origin_of(url: &str) -> Option<String> {
    let lower = url.trim().to_ascii_lowercase();
    let (scheme, rest, usual) = match lower.strip_prefix("https://") {
        Some(rest) => ("https", rest, ":443"),
        None => ("http", lower.strip_prefix("http://")?, ":80"),
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    let host = host.strip_suffix(usual).unwrap_or(host);
    (!host.is_empty() && !host.starts_with(':')).then(|| format!("{scheme}://{host}"))
}

/// How an origin is shown: without `https://`.
pub fn origin_label(origin: &str) -> &str {
    origin.strip_prefix("https://").unwrap_or(origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_are_scheme_host_and_unusual_port() {
        for (url, origin) in [
            ("https://Example.com/a?b#c", Some("https://example.com")),
            ("https://example.com:443/", Some("https://example.com")),
            (
                "https://example.com:8443/",
                Some("https://example.com:8443"),
            ),
            ("http://example.com:80", Some("http://example.com")),
            ("http://localhost:3000/x", Some("http://localhost:3000")),
            ("https://user:pw@example.com/", Some("https://example.com")),
            ("https://[::1]:9/", Some("https://[::1]:9")),
            ("file:///c:/x", None),
            ("about:blank", None),
            ("https:///x", None),
        ] {
            assert_eq!(origin_of(url).as_deref(), origin, "{url}");
        }
        assert_eq!(origin_label("https://a.test"), "a.test");
        assert_eq!(origin_label("http://a.test"), "http://a.test");
    }

    #[test]
    fn kinds_survive_the_database() {
        for kind in PermissionKind::ALL {
            assert_eq!(PermissionKind::from_stored(kind.as_str()), Some(kind));
        }
        assert_eq!(PermissionKind::from_stored("x"), None);
    }
}
