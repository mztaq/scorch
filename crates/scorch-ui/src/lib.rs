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
    launcher, matches_domain, DesktopAction, Transfer, TransferEvent, Window, WindowEvent,
    MAX_ACTIVE, MAX_RESTORED, MAX_URL, RELOAD, SETTINGS_LIMIT, TOGGLE, VISIBLE_TAB,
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

#[cfg(all(test, ignite_blood))]
mod desktop_bridge {
    use super::*;

    #[test]
    fn private_settings_skip_disk_and_regular_reads_are_bounded() {
        use std::fs;
        let root = std::env::temp_dir().join(format!("scorch-settings-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let dir = root.join("scorch");
        let path = dir.join("desktop-v1.json");
        let name = dir.to_str().unwrap();
        assert!(!Window::save_settings(name, true, b"{}"));
        assert_eq!(
            Window::load_settings(name, true),
            r#"{"asked":true,"privateWindow":true}"#
        );
        assert!(!dir.exists());
        assert!(!Window::save_settings(name, false, b"[]"));
        assert!(!Window::save_settings(name, false, b"{"));
        assert!(Window::save_settings(name, false, b"{}"));
        let input = r#"{"private\u0057indow":true,"name":"বাংলা","nested":[1,{"x":true}]}"#;
        assert!(Window::save_settings(name, false, input.as_bytes()));
        assert_eq!(
            Window::load_settings(name, false),
            r#"{"privateWindow":false,"name":"বাংলা","nested":[1,{"x":true}]}"#
        );
        assert!(!Window::save_settings(name, true, b"{}"));
        assert_eq!(fs::read_to_string(&path).unwrap(), input);
        assert_eq!(
            Window::load_settings(name, true),
            r#"{"asked":true,"privateWindow":true}"#
        );
        let oversized = format!("{{\"x\":\"{}\"}}", "a".repeat(SETTINGS_LIMIT));
        assert!(!Window::save_settings(name, false, oversized.as_bytes()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::{symlink, PermissionsExt};
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
            let moved = root.join("outside");
            fs::rename(&path, &moved).unwrap();
            symlink(&moved, &path).unwrap();
            assert!(Window::load_settings(name, false).is_empty());
            fs::remove_file(&path).unwrap();
        }
        fs::write(&path, oversized).unwrap();
        assert!(Window::load_settings(name, false).is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn launcher_restores_only_complete_unambiguous_records() {
        use launcher as plan;
        use std::fs;
        let folder = std::env::temp_dir().join(format!("job-scorch-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let dir = folder.as_os_str().as_encoded_bytes();
        let paused = folder.join("paused");
        let running = folder.join("running");
        let output = folder.join("file.bin");
        let path = output.as_os_str().as_encoded_bytes();
        let mut bytes = [0; 12320];
        bytes[..path.len()].copy_from_slice(path);
        let mut dest = [0; plan::DEST_SIZE];
        fs::write(&paused, &bytes[..4096]).unwrap();
        assert_eq!(plan::restore(dir, 0, &mut dest), plan::SKIP);
        fs::write(&paused, bytes).unwrap();
        assert_eq!(plan::restore(dir, 0, &mut dest), plan::HOLD);
        assert_eq!(&dest[..path.len()], path);
        assert_eq!(plan::ticket(dir, plan::CLAIM), plan::PAUSED);
        assert_eq!(plan::restore(dir, 0, &mut dest), plan::RECOVER);
        assert_eq!(plan::restore(dir, MAX_ACTIVE, &mut dest), plan::STOPPED);
        assert_eq!(plan::ticket(dir, plan::PARK), plan::RUNNING);
        fs::write(&running, b"conflict").unwrap();
        assert_eq!(plan::ticket(dir, plan::CLAIM), plan::INVALID);
        assert_eq!(fs::read(&running).unwrap(), b"conflict");
        assert_eq!(fs::read(&paused).unwrap(), bytes);
        fs::remove_file(&running).unwrap();
        fs::write(&output, b"already saved").unwrap();
        assert_eq!(plan::restore(dir, 0, &mut dest), plan::SKIP);
        #[cfg(unix)]
        {
            fs::remove_file(&output).unwrap();
            fs::rename(&paused, &output).unwrap();
            std::os::unix::fs::symlink(&output, &paused).unwrap();
            assert_eq!(plan::ticket(dir, plan::CLAIM), plan::INVALID);
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn transfer_events_cross_the_generated_abi() {
        assert!(DesktopAction::parse("continueDownload", true) == DesktopAction::Continue);
        assert!(DesktopAction::parse("continueDownload", false) == DesktopAction::Ignore);
        assert!(DesktopAction::parse("clearSite", true) == DesktopAction::ClearSite);
        assert!(!Window::external("https", Some("example.org"), true));
        let mut job = Transfer::default();
        assert!(Window::transfer(&mut job, TransferEvent::Connecting, b""));
        assert!(Window::transfer(
            &mut job,
            TransferEvent::Line,
            b"START 8 0"
        ));
        let mut buf = [0; 256];
        let n = launcher::snapshot(&job, 7, b"hidden/file.bin", b"", &mut buf);
        let json = std::str::from_utf8(&buf[..n as usize]).unwrap();
        assert!(json.contains(r#""name":"file.bin""#) && !json.contains("hidden"));
        assert!(json.contains(r#""lanes":"8""#) && json.contains(r#""resumable":false"#));
        assert!(Window::transfer(&mut job, TransferEvent::Stopped, b""));
        assert!(!Window::transfer(&mut job, TransferEvent::Line, b"RETRY"));
        assert_eq!(
            Window::layer([-5., 1., 2., 10.], [0., 0., 10., 5.], 1.25),
            Some(([0., 1., 2., 5.], 3, 5))
        );
    }
}
