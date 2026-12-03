//! HTTP authentication: reading what a server's challenge says about itself.

/// The `realm` of a challenge such as `Basic realm="Staff area"`, if it names one.
pub fn auth_realm(challenge: &str) -> Option<String> {
    let at = challenge.to_ascii_lowercase().find("realm=")? + "realm=".len();
    let rest = &challenge[at..];
    let realm = match rest.strip_prefix('"') {
        Some(quoted) => {
            let mut text = String::new();
            let mut chars = quoted.chars();
            loop {
                match chars.next()? {
                    '"' => break text,
                    '\\' => text.push(chars.next()?),
                    c => text.push(c),
                }
            }
        }
        None => rest.split([',', ' ']).next().unwrap_or_default().to_owned(),
    };
    (!realm.is_empty()).then_some(realm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn realms_are_read_quoted_or_not() {
        for (challenge, realm) in [
            (r#"Basic realm="Staff area""#, Some("Staff area")),
            (
                r#"Basic Realm="a \"b\"", charset="UTF-8""#,
                Some(r#"a "b""#),
            ),
            ("Basic realm=staff, charset=utf-8", Some("staff")),
            (r#"Basic realm="""#, None),
            (r#"Basic realm="unfinished"#, None),
            ("Negotiate", None),
        ] {
            assert_eq!(auth_realm(challenge).as_deref(), realm, "{challenge}");
        }
    }
}
