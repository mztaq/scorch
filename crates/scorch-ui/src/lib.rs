// SPDX-License-Identifier: MPL-2.0
//! Scorch desktop UI sources. The pinned Servo overlay compiles desktop.rs
//! with the embedder so it uses the same WebView types and GL context.

mod filter;
mod shell;
pub use filter::{matches_domain, Filter};
pub use shell::shell_url;

#[cfg(test)]
mod tests {
    #[test]
    fn desktop_assets_are_local_and_complete() {
        let template = include_str!("../desktop/shell.html");
        for slot in ["@settings@", "@shell@", "@style@"] {
            assert_eq!(template.matches(slot).count(), 1);
        }
        assert!(template.contains("default-src 'none'"));
        assert!(!template.contains("<iframe"));
        let css = include_str!("../desktop/style.css");
        assert!(css.contains("@manrope-regular@"));
        assert!(css.contains("@manrope-bold@"));
        assert!(include_str!("../desktop/OFL.txt").contains("Open Font License"));
        for script in [
            include_str!("../desktop/host.js"),
            include_str!("../desktop/shell.js"),
        ] {
            assert!(!script.to_ascii_lowercase().contains("</script"));
        }
    }
}

#[cfg(all(test, ignite_blood))]
mod parity {
    use super::*;

    fn encode(text: &str) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        for b in text.bytes() {
            if b.is_ascii_alphanumeric() || b"*-._".contains(&b) {
                out.push(char::from(b));
            } else {
                write!(out, "%{b:02X}").unwrap();
            }
        }
        out
    }

    #[test]
    fn packed_shell_matches_original_for_each_window() {
        for data in [
            r#""{}""#,
            r#""{\"privateWindow\":true}""#,
            r#""+%#😺@settings@\u003c/script>""#,
        ] {
            let actual = shell_url(data, |fragment| {
                assert_eq!(fragment, format!("JSON.parse({data})"));
                encode(fragment)
            });
            let expected = shell::original(data, encode);
            assert_eq!(actual.len(), expected.len());
            assert!(actual == expected);
        }
    }

    #[test]
    fn desktop_filters_match_reference_for_each_flag_combination() {
        let domains = [
            "",
            "example.test",
            "doubleclick.net",
            "a.adnxs.com",
            "img.googlesyndication.com.",
            "google-analytics.com",
            "connect.facebook.net",
            "notdoubleclick.net",
            "a.b.doubleclick.net",
            "adnxs.com.evil",
        ];
        for bits in 0..8 {
            let f = Filter::new(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            assert_eq!(f.enabled(), bits != 0);
            for top in domains {
                for host in domains {
                    for path in [
                        "",
                        "/f.m4v",
                        "/s.mp4",
                        "/a.WEBM",
                        "/f.Mov",
                        "/a.mov/js",
                        "/🙂",
                    ] {
                        assert_eq!(f.blocks(top, host, path), f.original(top, host, path));
                    }
                }
            }
        }
    }
}
