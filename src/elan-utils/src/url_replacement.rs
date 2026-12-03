//! URL replacements configured through the `url_replacements` setting in `settings.toml`.
//!
//! The schema mirrors [mise's URL replacements](https://mise.jdx.dev/url-replacements.html): each
//! entry maps a pattern to a replacement. If the pattern starts with `regex:`, the remainder is a
//! regular expression matched against the whole URL, and the replacement may reference capture
//! groups with `$1`, `$2`, ... Otherwise the pattern is a literal substring replaced wherever it
//! appears in the URL. This lets users behind a mirror redirect downloads (including URLs that come
//! from release metadata) without patching elan.

use crate::errors::*;
use regex::Regex;
use std::sync::OnceLock;

const REGEX_PREFIX: &str = "regex:";

#[derive(Debug)]
enum Replacement {
    Regex {
        pattern: Regex,
        replacement: String,
    },
    Substring {
        pattern: String,
        replacement: String,
    },
}

static REPLACEMENTS: OnceLock<Vec<Replacement>> = OnceLock::new();

/// Installs the `url_replacements` entries, compiling any `regex:` patterns. Called once at
/// startup from the parsed settings; later calls are ignored.
pub fn set_url_replacements(replacements: Vec<(String, String)>) -> Result<()> {
    let mut compiled = Vec::with_capacity(replacements.len());
    for (pattern, replacement) in replacements {
        if let Some(regex) = pattern.strip_prefix(REGEX_PREFIX) {
            let pattern = Regex::new(regex).chain_err(|| {
                format!("invalid regular expression in `url_replacements`: {regex}")
            })?;
            compiled.push(Replacement::Regex {
                pattern,
                replacement,
            });
        } else {
            compiled.push(Replacement::Substring {
                pattern,
                replacement,
            });
        }
    }
    let _ = REPLACEMENTS.set(compiled);
    Ok(())
}

/// Rewrites `url` using the first matching `url_replacements` entry, or returns it unchanged.
pub fn rewrite_url(url: &str) -> String {
    let Some(replacements) = REPLACEMENTS.get() else {
        return url.to_owned();
    };
    for replacement in replacements {
        match replacement {
            Replacement::Regex {
                pattern,
                replacement,
            } => {
                if pattern.is_match(url) {
                    return pattern.replace(url, replacement.as_str()).into_owned();
                }
            }
            Replacement::Substring {
                pattern,
                replacement,
            } => {
                if url.contains(pattern) {
                    return url.replace(pattern, replacement);
                }
            }
        }
    }
    url.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewrite(entries: &[(&str, &str)], url: &str) -> String {
        let replacements = entries
            .iter()
            .map(|(pattern, replacement)| {
                if let Some(regex) = pattern.strip_prefix(REGEX_PREFIX) {
                    Replacement::Regex {
                        pattern: Regex::new(regex).unwrap(),
                        replacement: (*replacement).to_owned(),
                    }
                } else {
                    Replacement::Substring {
                        pattern: (*pattern).to_owned(),
                        replacement: (*replacement).to_owned(),
                    }
                }
            })
            .collect::<Vec<_>>();
        apply(&replacements, url)
    }

    fn apply(replacements: &[Replacement], url: &str) -> String {
        for replacement in replacements {
            match replacement {
                Replacement::Regex {
                    pattern,
                    replacement,
                } => {
                    if pattern.is_match(url) {
                        return pattern.replace(url, replacement.as_str()).into_owned();
                    }
                }
                Replacement::Substring {
                    pattern,
                    replacement,
                } => {
                    if url.contains(pattern) {
                        return url.replace(pattern, replacement);
                    }
                }
            }
        }
        url.to_owned()
    }

    #[test]
    fn replaces_hostname_substring() {
        assert_eq!(
            rewrite(
                &[("github.com", "mirror.example")],
                "https://github.com/leanprover/lean4/releases/download/v4.0.0/lean.zip"
            ),
            "https://mirror.example/leanprover/lean4/releases/download/v4.0.0/lean.zip"
        );
    }

    #[test]
    fn replaces_with_regex_capture_groups() {
        assert_eq!(
            rewrite(
                &[(
                    r"regex:^https://github\.com/([^/]+)/([^/]+)/releases/download/(.+)",
                    "https://hub.example/github/$1/$2/$3"
                )],
                "https://github.com/leanprover/lean4/releases/download/v4.0.0/lean.zip"
            ),
            "https://hub.example/github/leanprover/lean4/v4.0.0/lean.zip"
        );
    }

    #[test]
    fn applies_first_matching_entry() {
        let entries = &[
            (
                r"regex:^https://github\.com/microsoft/(.+)",
                "https://internal.example/microsoft/$1",
            ),
            (
                r"regex:^https://github\.com/(.+)",
                "https://public.example/github/$1",
            ),
        ];
        assert_eq!(
            rewrite(entries, "https://github.com/microsoft/vscode"),
            "https://internal.example/microsoft/vscode"
        );
        assert_eq!(
            rewrite(entries, "https://github.com/leanprover/lean4"),
            "https://public.example/github/leanprover/lean4"
        );
    }

    #[test]
    fn leaves_unmatched_url_unchanged() {
        assert_eq!(
            rewrite(
                &[("github.com", "mirror.example")],
                "https://example.org/file"
            ),
            "https://example.org/file"
        );
    }
}
