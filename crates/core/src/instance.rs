//! What passes between a start of the browser and the one already running (ADR-012), and what a
//! command line may ask to have opened.

use std::path::Path;

/// First line of a message, so that anything else written to the pipe is ignored.
const HEADER: &str = "inkr-open 1";

/// More than any real start asks for.
const MOST_ADDRESSES: usize = 32;

/// A stable number for a text (FNV-1a): the same in every build, unlike the standard hasher.
fn fingerprint(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The pipe the running browser of the profile in `folder` listens on.
pub fn pipe_name(folder: &Path) -> String {
    let folder = folder.to_string_lossy().to_lowercase();
    format!(r"\\.\pipe\inkr-{:016x}", fingerprint(&folder))
}

/// Whether another program may ask the browser to open `address`: web pages and local files, not
/// scripts, data or the browser's own pages.
pub fn is_external_address(address: &str) -> bool {
    let lower = address.to_ascii_lowercase();
    ["http://", "https://", "file:///"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
        && !address.contains(['\n', '\r', '\0'])
}

/// The address of a local file.
pub fn file_address(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut address = String::from("file:///");
    for byte in text.trim_start_matches('/').bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b':' | b'-' | b'_' | b'.' | b'~') {
            address.push(char::from(byte));
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }
    address
}

/// The message asking for `addresses` (none: just open a window).
pub fn encode(addresses: &[String]) -> String {
    let mut message = String::from(HEADER);
    for address in addresses {
        message.push('\n');
        message.push_str(address);
    }
    message
}

/// The addresses a message asks for; `None` if it is not one of ours.
pub fn decode(message: &str) -> Option<Vec<String>> {
    let mut lines = message.split('\n');
    (lines.next()? == HEADER).then(|| {
        lines
            .filter(|a| is_external_address(a))
            .take(MOST_ADDRESSES)
            .map(str::to_owned)
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_profile_folder_has_its_own_pipe_whatever_the_case() {
        let a = pipe_name(Path::new(r"C:\Data\Inkr\Profiles\Default"));
        assert_eq!(a, pipe_name(Path::new(r"c:\data\inkr\profiles\default")));
        assert_ne!(a, pipe_name(Path::new(r"C:\Data\Inkr\Profiles\profile-2")));
        assert!(a.starts_with(r"\\.\pipe\inkr-"));
    }

    #[test]
    fn only_web_and_file_addresses_come_from_outside() {
        for ok in ["http://a.test", "HTTPS://a.test/x?y", "file:///C:/a.html"] {
            assert!(is_external_address(ok), "{ok}");
        }
        for bad in [
            "javascript:alert(1)",
            "data:text/html,x",
            "inkr://settings",
            "file://server/share",
            "chrome-extension://a/b",
            "--private",
            "http://a.test\nfile:///x",
        ] {
            assert!(!is_external_address(bad), "{bad}");
        }
    }

    #[test]
    fn files_become_addresses() {
        assert_eq!(
            file_address(Path::new(r"C:\My Pages\a#1?.html")),
            "file:///C:/My%20Pages/a%231%3F.html"
        );
    }

    #[test]
    fn messages_round_trip_and_strangers_are_ignored() {
        let addresses = vec!["https://a.test/".to_owned(), "file:///C:/b.htm".to_owned()];
        assert_eq!(decode(&encode(&addresses)), Some(addresses));
        assert_eq!(decode(&encode(&[])), Some(Vec::new()));
        assert_eq!(decode("hello"), None);
        assert_eq!(
            decode("inkr-open 1\njavascript:1\nhttps://ok.test/"),
            Some(vec!["https://ok.test/".to_owned()])
        );
    }
}
