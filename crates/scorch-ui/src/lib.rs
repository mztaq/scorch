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
    allow_clear, launcher, matches_domain, resize_edge, ByteBuffer, DesktopAction, HostAction,
    Navigation, Packet, Reply, Tab, Transfer, TransferEvent, Window, WindowEvent, WordBuffer,
    MAX_ACTIVE, MAX_RESTORED, MAX_URL, POLICY, RELOAD, SETTINGS_LIMIT, TOGGLE, VISIBLE_TAB,
};
#[cfg(ignite_blood)]
pub use shell::{shell_url, window_url};

/// The picker borrows a path resolved by the platform implementation in Blood.
#[cfg(ignite_blood)]
pub fn download_directory() -> Option<String> {
    ignite_native::portable::read_text(512, launcher::download_dir)
}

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

    #[test]
    fn packed_shell_inserts_encoded_settings_once_per_window() {
        for (data, fragment) in [
            ("", "JSON.parse%28%22%7B%7D%22%29"),
            (
                r#"{"privateWindow":true}"#,
                "%5C%22privateWindow%5C%22%3Atrue",
            ),
            (
                r#"{"text":"+%#😺@settings@</script>"}"#,
                "%2B%25%23%F0%9F%98%BA%40settings%40%5Cu003c%2Fscript%3E",
            ),
        ] {
            let actual = shell_url(data).unwrap();
            assert!(actual.starts_with("data:text/html;charset=utf-8,"));
            assert_eq!(actual.matches(fragment).count(), 1);
            assert!(!actual.contains("@settings@"));
        }
        let large = format!(r#"{{"text":"{}"}}"#, "<".repeat(8192));
        assert!(shell_url(&large)
            .unwrap()
            .contains(&"%5Cu003c".repeat(8192)));
        assert!(shell_url(&"a".repeat(SETTINGS_LIMIT + 65)).is_none());
    }

    #[test]
    fn desktop_filter_flags_reach_the_correct_blood_rules() {
        for bits in 0..8 {
            let f = Filter::from_flags(bits);
            assert_eq!(f.enabled(), bits != 0);
            assert_eq!(
                f.blocks("example.test", "doubleclick.net", "/"),
                bits & 1 != 0
            );
            assert_eq!(
                f.blocks("example.test", "google-analytics.com", "/"),
                bits & 2 != 0
            );
            assert_eq!(
                f.blocks("example.test", "example.test", "/a.WEBM"),
                bits & 4 != 0
            );
        }
    }

    #[test]
    fn private_session_owns_only_its_issued_directories() {
        use std::{ffi::CStr, path::Path};
        let mut root = [0; launcher::DEST_SIZE];
        let mut job = [0; launcher::DEST_SIZE];
        let token = launcher::private_root(&mut root);
        assert_ne!(token, 0);
        let name = CStr::from_bytes_until_nul(&root).unwrap().to_str().unwrap();
        let dir = Path::new(name);
        assert!(dir.is_dir());
        assert!(launcher::record(name.as_bytes(), &mut job));
        let path = Path::new(CStr::from_bytes_until_nul(&job).unwrap().to_str().unwrap());
        assert!(path.is_dir());
        assert_eq!(path.parent(), Some(dir));
        assert!(launcher::release(token));
        assert!(!dir.exists());
        assert!(!launcher::release(token));
    }
}

#[cfg(all(test, ignite_blood))]
mod desktop {
    use super::*;

    #[test]
    fn independent_windows_route_input_through_the_generated_abi() {
        let main = Window::default();
        let private = Window::default();
        let start = Packet::decode(r#"Scorch/{"seq":1,"layout":[{"id":5,"rev":8,"url":"https://a","box":[20,90,200,300]}]}"#).unwrap();
        let mut action = [1];
        main.batch(&start, &mut action, &mut []);
        assert_eq!(main.script(5, "fn").unwrap(), r#"(fn)(JSON.parse("{}"))"#);
        assert!(private.script(5, "fn").is_none());
        assert_eq!(action[0] & (TOGGLE | VISIBLE_TAB), TOGGLE | VISIBLE_TAB);
        main.event(WindowEvent::Activate);
        assert!(main.active());
        assert_eq!(main.motion(44., 186., 2.), (4., 6.));
        main.event(WindowEvent::Press);
        assert_eq!(main.focus(), 5);
        assert_eq!(main.motion(10., 40., 2.), (-30., -140.));
        assert_eq!(private.motion(44., 186., 2.), (44., 186.));
        assert_eq!((private.focus(), private.pointer()), (0, 0));
        let mut retired = [0];
        let hide =
            Packet::decode(r#"Scorch/{"seq":2,"layout":[{"id":5,"rev":9,"url":"https://b"}]}"#)
                .unwrap();
        action[0] = 1;
        main.batch(&hide, &mut action, &mut retired);
        assert_eq!(
            action[0] & (TOGGLE | RELOAD | VISIBLE_TAB | POLICY),
            TOGGLE | RELOAD
        );
        assert_eq!(retired, [0]);
        assert_eq!((main.focus(), main.pointer()), (0, 0));
        let clear = Packet::decode(r#"Scorch/{"seq":3,"layout":[]}"#).unwrap();
        main.batch(&clear, &mut [], &mut retired);
        assert_eq!(retired, [5]);
        assert!(main.script(5, "fn").is_none());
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
        let regular = launcher::open(false, root.as_os_str().as_encoded_bytes());
        assert!(launcher::save(regular, input.as_bytes()));
        let initial = window_url(regular).unwrap();
        assert_eq!(
            Some(initial),
            shell_url(&Window::load_settings(name, false))
        );
        assert!(launcher::close(regular));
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
        #[cfg(unix)]
        use std::os::unix::ffi::OsStrExt;
        let base = std::env::temp_dir().join(format!("scorch-manager-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        let folder = base.join("scorch").join("jobs").join("job-1");
        fs::create_dir_all(&folder).unwrap();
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
        // Verify per-window state through the same ABI as the Servo host.
        let root = base.as_os_str().as_encoded_bytes();
        let duplicate_folder = folder.with_file_name("job-2");
        fs::create_dir(&duplicate_folder).unwrap();
        fs::write(duplicate_folder.join("paused"), bytes).unwrap();
        fs::create_dir(folder.with_file_name("unrelated")).unwrap();
        #[cfg(unix)]
        fs::create_dir(folder.with_file_name(std::ffi::OsStr::from_bytes(b"job-\xff"))).unwrap();
        let manager = plan::open(false, root);
        let private = plan::open(true, root);
        assert_ne!(manager, 0);
        assert_ne!(private, 0);
        let download = DesktopAction::Download as u8;
        assert_eq!(
            plan::dispatch(manager, download, 0, true),
            plan::PICK | plan::START
        );
        assert_eq!(plan::dispatch(manager, download, 0, false) & plan::PICK, 0);
        assert!(plan::save(private, b"{}"));
        assert!(!base.join("scorch/desktop-v1.json").exists());
        assert!(!plan::save(manager, b"[]"));
        let mut short = [42; 1];
        let n = plan::list(manager, &mut short) as usize;
        assert_eq!(short, [42]);
        let mut list = vec![0; n];
        assert_eq!(plan::list(manager, &mut list) as usize, n);
        let text = std::str::from_utf8(&list).unwrap();
        assert_eq!(text.matches("\"state\":\"Paused\"").count(), 1);
        assert!(text.contains("\"name\":\"file.bin\""));
        assert!(!text.contains("job-"));
        let mut event = vec![0; n + 32];
        let len = plan::update(manager, &mut event) as usize;
        assert_eq!(
            std::str::from_utf8(&event[..len]).unwrap(),
            format!(r#"{{"transfers":{text}}}"#)
        );
        assert_eq!(plan::list(private, &mut list), 2);
        assert_eq!(&list[..2], b"[]");
        assert!(matches!(
            plan::picker(plan::prepare(manager, false)),
            Ok(plan::Picker::Open(_, _, "scorch"))
        ));
        assert!(matches!(
            plan::picker(plan::prepare(manager, true)),
            Ok(plan::Picker::Save(_, "download.bin"))
        ));
        assert!(matches!(
            plan::picker(plan::LIMIT),
            Err("Four transfers already running")
        ));
        let duplicate = plan::submit(manager, plan::START, path, b"");
        assert_eq!(
            plan::ERRORS[duplicate as usize],
            "Use the controls on the existing download"
        );
        assert_ne!(
            plan::control(manager, DesktopAction::Pause as u8, u64::MAX),
            0
        );
        assert!(plan::close(manager));
        assert!(!plan::close(manager));
        assert!(plan::close(private));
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
        fs::remove_dir_all(base).unwrap();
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
    }

    #[test]
    fn page_callbacks_during_a_drain_are_delivered_next_time() {
        let w = Window::default();
        let packet = Packet::decode(
            r#"Scorch/{"seq":1,"layout":[{"id":11,"url":"https://a","box":[0,90,100,100]}]}"#,
        )
        .unwrap();
        w.batch(&packet, &mut [1], &mut []);
        let mut seen = Vec::new();
        w.updates(|id, changed, apply| {
            seen.push((id, changed, apply));
            w.notify(id, true);
            w.notify(id, false);
            w.updates(|_, _, _| panic!("nested drain"));
        });
        w.updates(|id, changed, apply| seen.push((id, changed, apply)));
        assert_eq!(seen, [(11, false, true), (11, true, true)]);
        w.updates(|_, _, _| panic!("duplicate callback"));
    }

    #[test]
    fn overlapping_views_paint_in_reverse_hit_order_at_each_scale() {
        let window = Window::default();
        let start = Packet::decode(r#"Scorch/{"seq":1,"layout":[{"id":2,"url":"https://a","box":[0,90,200,200]},{"id":9,"url":"https://b","box":[10,90,200,200]}]}"#).unwrap();
        window.batch(&start, &mut [1, 1], &mut []);
        window.motion(32., 160., 1.);
        for scale in [1., 1.25, 2.] {
            let mut views = vec![];
            window.paint([0., 0., 180., 180.], scale, |id, _, width, height| {
                views.push(id);
                if id == 2 {
                    assert_eq!(width, (180. * scale) as u32);
                    assert_eq!(height, (90. * scale).round() as u32);
                }
            });
            assert_eq!(views, [0, 9, 2]);
            assert_eq!(views.last(), Some(&window.pointer()));
        }
    }
}

#[cfg(all(test, ignite_blood))]
mod packets {
    use super::*;

    #[test]
    fn shell_dispatch_uses_blood_routes_and_private_window_handle() {
        let handle = launcher::desktop(true);
        assert_ne!(handle, 0);
        assert!(launcher::close(handle));
        let message = Packet::decode(r#"Scorch/{"seq":1,"layout":[],"commands":[["incognito"],["downloadStatus"],["reload",5],["resize","ne"]]}"#).unwrap();
        assert!(message.initial_layout());
        let mut actions = message.commands().map(|(op, id, _)| (op.host(), id));
        assert!(matches!(
            actions.next(),
            Some((HostAction::Launch(DesktopAction::Incognito, false), 0))
        ));
        assert!(matches!(
            actions.next(),
            Some((HostAction::Launch(DesktopAction::Status, true), 0))
        ));
        assert!(matches!(
            actions.next(),
            Some((HostAction::Page(DesktopAction::Reload), 5))
        ));
        assert!(matches!(actions.next(), Some((HostAction::Resize, 5))));
        assert_eq!(resize_edge(5, false), 5);
        assert_eq!(resize_edge(5, true), 0);
        assert_eq!(resize_edge(u64::MAX, false), 0);
        assert!(allow_clear("example.org", "example.org"));
        assert!(!allow_clear("www.example.org", "example.org"));
    }

    #[test]
    fn shell_batch_preserves_escaped_fields_and_routes_actions() {
        let msg = Packet::decode(r#"Scorch/{"seq":12,"settings":{"name":"a\u0020b"},"layout":[null,{"id":0},{"id":5,"rev":8,"url":"https:\/\/example.org\/a\u0020b","box":[-1.25,90,600,420],"policy":{"ads":true,"trackers":"true","dataSaver":true,"keywords":["\ud83d\ude3a"]}},{"id":6,"url":"https://example.net","box":null}],"commands":[["unknown"],["reload"],["continueDownload",0],["clearSite",5,"example.org"],["download","https://a/\u0062"],["resize","sw"]]}"#).unwrap();
        assert_eq!(msg.sequence(), 12);
        assert_eq!(msg.settings().unwrap(), br#"{"name":"a\u0020b"}"#);
        let mut tabs = msg.layout().unwrap();
        assert_eq!(tabs.len(), 2);
        let t = tabs.next().unwrap();
        assert_eq!((t.id, t.revision, t.url), (5, 8, "https://example.org/a b"));
        assert_eq!(t.bounds, [-1.25, 90., 600., 420.]);
        assert_eq!(t.filters, 5);
        assert!(t.policy.contains(r#""keywords":["\ud83d\ude3a"]"#));
        let hidden = tabs.next().unwrap();
        assert_eq!((hidden.bounds, hidden.filters), ([0.; 4], 0));
        use DesktopAction::*;
        assert!(msg.commands().eq([
            (Continue, 0, ""),
            (ClearSite, 5, "example.org"),
            (Download, 0, "https://a/b"),
            (Resize, 8, "sw")
        ]));
    }

    #[test]
    fn packet_limits_and_large_metadata_retry() {
        for title in [
            "",
            "{}",
            r#"{"seq":1}"#,
            "Scorch/{}",
            "Scorch/null",
            "Scorch/{",
        ] {
            assert!(Packet::decode(title).is_none());
        }
        let huge = format!(
            r#"Scorch/{{"seq":1,"settings":{{"x":"{}"}}}}"#,
            "a".repeat(SETTINGS_LIMIT * 3)
        );
        assert!(Packet::decode(&huge).is_none());
        let rows = (1..=160)
            .map(|id| {
                format!(r#"{{"id":{id},"url":"https://example.org/{id}","policy":{{"ads":true}}}}"#)
            })
            .collect::<Vec<_>>()
            .join(",");
        let msg = Packet::decode(&format!(
            r#"Scorch/{{"seq":2,"layout":[{rows}],"commands":[["reload",160]]}}"#
        ))
        .unwrap();
        let tabs = msg.layout().unwrap();
        assert_eq!(tabs.len(), 160);
        assert_eq!(tabs.last().unwrap().url, "https://example.org/160");
        assert!(msg.commands().eq([(DesktopAction::Reload, 160, "")]));
        let msg = Packet::decode(r#"Scorch/{"seq":3,"commands":[["downloadStatus"]]}"#).unwrap();
        assert!(msg.layout().is_none() && msg.settings().is_none());
    }

    #[test]
    fn blood_escapes_site_data_and_preserves_the_host_protocol() {
        assert_eq!(Reply::Ack.encode(12, "", "", 0), r#"{"ack":12}"#);
        assert_eq!(Reply::Focus.encode(9, "", "", 0), r#"{"focus":9}"#);
        assert_eq!(
            Reply::StorageError.encode(0, "", "", 0),
            r#"{"storageError":true}"#
        );
        let title = "\"\\\n);alert(1)//😺";
        assert_eq!(
            Reply::Page.encode(5, "https://a/", title, 2),
            r#"{"id":5,"url":"https://a/","title":"\"\\\n);alert(1)//😺","back":false,"next":true}"#
        );
        let policy = r#"{"value":"\""}"#;
        assert_eq!(
            Reply::Policy.encode(0, policy, "", 0),
            r#""{\"value\":\"\\\"\"}""#
        );
        let long = "\"".repeat(1024);
        assert_eq!(
            Reply::Notice.encode(0, &long, "", 0),
            format!("{{\"notice\":\"{}\"}}", "\\\"".repeat(1024))
        );
    }
}
