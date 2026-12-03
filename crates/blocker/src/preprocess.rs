//! uBlock's `!#if` blocks: rules meant for other browsers or abilities Inkr does not have are
//! taken out before the lists are compiled. `!#include` is not followed.

/// What is true of Inkr, in the lists' own words. Every other name is false.
fn is_true(name: &str) -> bool {
    matches!(name, "env_chromium" | "ext_ublock" | "true")
}

/// `a && !b || c`, with parentheses.
fn evaluate(expression: &str) -> bool {
    let spaced = expression
        .replace('(', " ( ")
        .replace(')', " ) ")
        .replace('!', " ! ")
        .replace("&&", " && ")
        .replace("||", " || ");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();
    let mut at = 0;
    either(&tokens, &mut at, 0)
}

/// Deeper nesting than any list has; stops a hostile one from using up the stack.
const DEEPEST: u32 = 32;

fn either(tokens: &[&str], at: &mut usize, depth: u32) -> bool {
    let mut value = both(tokens, at, depth);
    while tokens.get(*at) == Some(&"||") {
        *at += 1;
        value |= both(tokens, at, depth);
    }
    value
}

fn both(tokens: &[&str], at: &mut usize, depth: u32) -> bool {
    let mut value = one(tokens, at, depth);
    while tokens.get(*at) == Some(&"&&") {
        *at += 1;
        value &= one(tokens, at, depth);
    }
    value
}

fn one(tokens: &[&str], at: &mut usize, depth: u32) -> bool {
    let Some(&token) = tokens.get(*at) else {
        return false;
    };
    *at += 1;
    if depth >= DEEPEST {
        return false;
    }
    match token {
        "!" => !one(tokens, at, depth + 1),
        "(" => {
            let value = either(tokens, at, depth + 1);
            *at += 1; // ")"
            value
        }
        name => is_true(name),
    }
}

/// `list` without the lines of blocks that do not apply.
pub fn apply_conditions(list: &str) -> String {
    // One entry per open block: (this branch is kept, the condition itself).
    let mut open: Vec<(bool, bool)> = Vec::new();
    let mut kept = String::with_capacity(list.len());
    for line in list.lines() {
        if let Some(condition) = line.strip_prefix("!#if ") {
            let value = evaluate(condition);
            open.push((value, value));
        } else if line.trim_end() == "!#else" {
            if let Some(block) = open.last_mut() {
                block.0 = !block.1;
            }
        } else if line.trim_end() == "!#endif" {
            open.pop();
        } else if open.iter().all(|block| block.0) {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_follow_what_inkr_is() {
        for (expression, value) in [
            ("env_chromium", true),
            ("env_firefox", false),
            ("!env_firefox", true),
            ("env_chromium && ext_ubol", false),
            ("env_firefox || ext_ublock", true),
            ("!(env_firefox || env_mobile) && env_chromium", true),
            ("cap_html_filtering", false),
            ("", false),
        ] {
            assert_eq!(evaluate(expression), value, "{expression}");
        }
        assert!(!evaluate(&"(".repeat(100_000)));
    }

    #[test]
    fn blocks_that_do_not_apply_are_removed() {
        let list = "a\n!#if env_firefox\nb\n!#if env_chromium\nc\n!#endif\n!#else\nd\n!#endif\n\
                    !#if env_chromium\ne\n!#else\nf\n!#endif\ng";
        assert_eq!(apply_conditions(list), "a\nd\ne\ng\n");
        assert_eq!(apply_conditions("!#endif\n!#else\nh"), "h\n");
    }
}
