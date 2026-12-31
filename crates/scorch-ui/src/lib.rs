// SPDX-License-Identifier: MPL-2.0
//! Scorch desktop UI sources. The pinned Servo overlay compiles desktop.rs
//! with the embedder so it uses the same WebView types and GL context.

#[cfg(ignite_blood)]
mod filter;
#[cfg(ignite_blood)]
mod shell;
#[cfg(ignite_blood)]
pub use filter::Filter;
#[cfg(ignite_blood)]
pub use ignite_native::portable::{
    matches_domain, Window, WindowEvent, RELOAD, TOGGLE, VISIBLE_TAB,
};
#[cfg(ignite_blood)]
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

#[cfg(all(test, ignite_blood))]
mod desktop {
    use super::*;

    #[test]
    fn independent_windows_route_input_through_the_generated_abi() {
        let main = Window::default();
        let private = Window::default();
        let bits = |v: f32| u64::from(v.to_bits());
        let mut row = [5, 9, 0, 0, bits(20.), bits(90.), bits(200.), bits(300.)];
        let mut action = [0];
        main.layout(&[row], &mut action, &mut []);
        assert_eq!(action[0] & (TOGGLE | VISIBLE_TAB), TOGGLE | VISIBLE_TAB);
        main.event(WindowEvent::Activate);
        assert!(main.active());
        assert_eq!(main.motion(44., 186., 2.), (4., 6.));
        main.event(WindowEvent::Press);
        assert_eq!(main.focus(), 5);
        assert_eq!(main.motion(10., 40., 2.), (-30., -140.));
        assert_eq!(private.motion(44., 186., 2.), (44., 186.));
        assert_eq!((private.focus(), private.pointer()), (0, 0));
        let mut retired = [5, 12];
        row[2] = 8;
        row[3] = 2;
        row[6] = 0;
        main.layout(&[row], &mut action, &mut retired);
        assert_eq!(action[0] & (TOGGLE | RELOAD | VISIBLE_TAB), TOGGLE | RELOAD);
        assert_eq!(retired, [0, 12]);
        assert_eq!((main.focus(), main.pointer()), (0, 0));
        main.layout(&[], &mut [], &mut retired);
        assert_eq!(main.motion(44., 186., 2.), (44., 186.));
        assert!(matches_domain("a.example.org", "example.org"));
        assert!(!matches_domain("notexample.org", "example.org"));
    }
}
