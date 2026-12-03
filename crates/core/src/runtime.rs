//! Which WebView2 runtimes are good enough.

/// The oldest major version with the interfaces private windows need
/// (`ICoreWebView2Environment10`); newer features check for themselves and do without.
pub const MINIMUM_RUNTIME: u32 = 101;

/// Whether a runtime of this version (`major.minor.build.patch`, perhaps followed by a channel
/// name) can run the browser. A version that cannot be read is given the benefit of the doubt.
pub fn runtime_is_enough(version: &str) -> bool {
    version
        .split(['.', ' '])
        .next()
        .and_then(|major| major.trim().parse::<u32>().ok())
        .is_none_or(|major| major >= MINIMUM_RUNTIME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_runtimes_are_refused_and_odd_ones_allowed() {
        assert!(runtime_is_enough("140.0.3485.54"));
        assert!(runtime_is_enough("101.0.1210.39"));
        assert!(!runtime_is_enough("90.0.818.66"));
        assert!(runtime_is_enough("150.0.1.0 canary"));
        assert!(runtime_is_enough("unknown"));
    }
}
