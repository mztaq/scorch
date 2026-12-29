// SPDX-License-Identifier: MPL-2.0
//! Scorch desktop UI sources. The pinned Servo overlay compiles desktop.rs
//! with the embedder so it uses the same WebView types and GL context.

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
