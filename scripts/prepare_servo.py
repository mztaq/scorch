#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Apply Scorch branding and experimental Ignite overlays to pinned Servo."""
import argparse
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REVISION = (ROOT / "engine" / "servo-revision.txt").read_text().strip()


def replace_once(path: Path, old: str, new: str) -> None:
    source = path.read_text(encoding="utf-8")
    if source.count(new) == 1:
        return
    if source.count(old) == 1:
        path.write_text(source.replace(old, new, 1), encoding="utf-8")
    else:
        raise RuntimeError(f"Unexpected upstream source: {path}")


def insert_local_lock_package(lock: Path, name: str) -> None:
    stanza = f'[[package]]\nname = "{name}"\nversion = "0.1.0"\n\n'
    source = lock.read_text(encoding="utf-8")
    if source.count(stanza) == 1:
        return
    if f'[[package]]\nname = "{name}"\n' in source:
        raise RuntimeError(f"Unexpected lockfile package: {name}")
    replace_once(lock, '[[package]]\nname = "image"\n', stanza + '[[package]]\nname = "image"\n')


def integrate_ignite(checkout: Path) -> None:
    """Wire the reviewed text length hook without changing any parser or security policy."""
    import os

    base = checkout / "components" / "shared" / "base"
    relative = Path(os.path.relpath(ROOT / "crates" / "ignite-native", base)).as_posix()
    replace_once(
        base / "Cargo.toml",
        "[dependencies]\naccesskit",
        f'[dependencies]\nignite-native = {{ path = "{relative}", features = ["native-asm"] }}\naccesskit',
    )
    replace_once(
        base / "text.rs",
        "        Self(string.bytes().map(len_utf16_for_utf8_byte).sum())\n\n        // TODO: after upgrading to a Rust version (1.99?) that includes that PR,\n        // replace the above with:\n\n        // // `EncodeUtf16::count` is optimized in https://github.com/rust-lang/rust/pull/159467\n        // Self(string.encode_utf16().count())",
        "        if let Some(units) = ignite_native::utf16_len_accelerated(string) {\n            return Self(units as u32);\n        }\n        Self(string.bytes().map(len_utf16_for_utf8_byte).sum())",
    )
    # A local dependency with no Cargo dependencies. Preserve every pinned
    # upstream version and make --locked builds work without a lockfile refresh.
    lock = checkout / "Cargo.lock"
    insert_local_lock_package(lock, "ignite-native")
    # Scope the dependency entry to the exact upstream package stanza.
    source = lock.read_text(encoding="utf-8")
    start = source.index('[[package]]\nname = "servo-base"\n')
    end = source.find("\n[[package]]", start + 1)
    if end == -1:
        end = len(source)
    block = source[start:end]
    if ' "ignite-native",\n' not in block:
        marker = ' "crossbeam-channel",\n'
        if block.count(marker) != 1:
            raise RuntimeError("Unexpected servo-base lockfile entry")
        lock.write_text(
            source[:start] + block.replace(marker, marker + ' "ignite-native",\n', 1)
            + source[end:],
            encoding="utf-8",
        )
    replace_once(
        base / "text.rs",
        "    fn test_utf16_length() {",
        "    fn test_utf16_length() {\n"
        '        for seed in ["a", "é", "漢", "😀", "aé漢😀"] {\n'
        "            let text = seed.repeat(4097);\n"
        "            assert_eq!(\n"
        "                Utf16CodeUnits::length_of(AssumeUnder4GB, &text),\n"
        "                Utf16CodeUnits(text.encode_utf16().count() as u32)\n"
        "            );\n"
        "        }",
    )


def integrate_flow(checkout: Path) -> None:
    """Install a default-off admission gate at Servo's actual HTTP transport boundary."""
    import os

    net = checkout / "components" / "net"
    relative = Path(os.path.relpath(ROOT / "crates" / "ignite-network", net)).as_posix()
    replace_once(
        net / "Cargo.toml",
        '[dependencies]\naws-lc-rs',
        f'[dependencies]\nignite-network = {{ path = "{relative}" }}\naws-lc-rs',
    )
    replace_once(
        net / "Cargo.toml",
        'tokio = { workspace = true, features = ["fs", "macros", "rt-multi-thread", "sync"] }',
        'tokio = { workspace = true, features = ["fs", "macros", "rt-multi-thread", "sync", "time"] }',
    )
    replace_once(net / "lib.rs", "pub mod image_cache;\n", "pub mod image_cache;\npub mod ignite_flow;\n")
    shutil.copyfile(ROOT / "engine" / "ignite_flow.rs", net / "ignite_flow.rs")
    shutil.copyfile(ROOT / "engine" / "ignite_flow_tests.rs", net / "tests" / "ignite_flow.rs")
    replace_once(net / "tests" / "main.rs", "mod image_cache;\n", "mod image_cache;\nmod ignite_flow;\n")
    # Public/private HttpState and the upstream integration-test constructor.
    for path, marker in [
        (net / "resource_thread.rs", "    let http_state = HttpState {\n"),
        (net / "resource_thread.rs", "    let private_http_state = HttpState {\n"),
        (net / "tests" / "main.rs", "    HttpState {\n"),
    ]:
        gate = ("std::sync::Arc::new(crate::ignite_flow::FlowGate::public())"
                if marker == "    let http_state = HttpState {\n" else "Default::default()")
        replace_once(path, marker, marker + f"        ignite_flow: {gate},\n")
    replace_once(net / "resource_thread.rs", "                http_state.http_cache.clear();",
                 "                http_state.ignite_flow.clear_recall();\n                http_state.http_cache.clear();")
    loader = net / "http_loader.rs"
    replace_once(
        loader, "pub struct HttpState {\n",
        "pub struct HttpState {\n    pub ignite_flow: StdArc<crate::ignite_flow::FlowGate>,\n",
    )
    cancellation = net / "fetch" / "methods.rs"
    replace_once(
        cancellation,
        "pub struct CancellationListener {\n    cancelled: AtomicBool,\n}",
        "pub struct CancellationListener {\n    cancelled: AtomicBool,\n"
        "    notice: tokio::sync::Notify,\n}",
    )
    replace_once(
        cancellation, "self.cancelled.load(Ordering::Relaxed)",
        "self.cancelled.load(Ordering::Acquire)",
    )
    replace_once(
        cancellation,
        "        self.cancelled.store(true, Ordering::Relaxed)\n    }",
        "        self.cancelled.store(true, Ordering::Release);\n"
        "        self.notice.notify_waiters();\n    }\n\n"
        "    pub(crate) async fn wait_cancelled(&self) {\n"
        "        let notified = self.notice.notified();\n"
        "        tokio::pin!(notified);\n"
        "        notified.as_mut().enable();\n"
        "        if !self.cancelled() {\n            notified.await;\n        }\n    }",
    )
    # This exact marker is specific to the actual network fetch, after cache
    # selection and fetch/CORS checks. Redirects re-enter this function.
    replace_once(
        loader,
        "    let url = request.current_url();\n    let request_id = request.id.0;",
        """    let flow_permit = if crate::ignite_flow::enabled() {
        if let Some((scope, priority)) = context.state.ignite_flow.classify_for_load(request) {
            tokio::select! {
                biased;
                _ = context.cancellation_listener.wait_cancelled() => {
                    return Response::network_error(NetworkError::LoadCancelled);
                },
                permit = context.state.ignite_flow.acquire(scope, priority) => permit,
            }
        } else {
            None
        }
    } else {
        None
    };
    if flow_permit.is_some() && context.cancellation_listener.cancelled() {
        if let Some(permit) = flow_permit {
            permit.finish(ignite_network::Outcome::Cancelled);
        }
        return Response::network_error(NetworkError::LoadCancelled);
    }
    let url = request.current_url();
    let request_id = request.id.0;""",
    )
    replace_once(
        loader,
        "    let cancellation_listener = context.cancellation_listener.clone();\n"
        "    if cancellation_listener.cancelled() {\n"
        "        return Response::network_error(NetworkError::LoadCancelled);\n    }",
        """    let cancellation_listener = context.cancellation_listener.clone();
    if cancellation_listener.cancelled() {
        if let Some(permit) = flow_permit {
            permit.finish(ignite_network::Outcome::Cancelled);
        }
        return Response::network_error(NetworkError::LoadCancelled);
    }
    let flow_cancel = cancellation_listener.clone();
    let flow_status = response_stream.status();
    let flow_congested = matches!(flow_status.as_u16(), 429 | 503) &&
        response_stream.headers().contains_key(header::RETRY_AFTER);""",
    )
    # Move the admission permit into the body task, not the headers future.
    replace_once(
        loader,
        "    spawn_task(\n        response_stream\n            .into_body()",
        "    let flow_body_task = response_stream\n            .into_body()",
    )
    replace_once(
        loader,
        "                let _ = done_sender3.send(Data::Done);\n"
        "            }),\n    );",
        """                let _ = done_sender3.send(Data::Done);
            });
    spawn_task(async move {
        let result = flow_body_task.await;
        if let Some(permit) = flow_permit {
            let outcome = if flow_cancel.cancelled() {
                ignite_network::Outcome::Cancelled
            } else if result.is_ok() && flow_congested {
                ignite_network::Outcome::Congested
            } else if result.is_ok() && (flow_status.is_success() || flow_status.is_redirection()) {
                ignite_network::Outcome::Success
            } else {
                ignite_network::Outcome::OtherFailure
            };
            permit.finish(outcome);
        }
        result
    });""",
    )
    lock = checkout / "Cargo.lock"
    insert_local_lock_package(lock, "ignite-network")
    source = lock.read_text(encoding="utf-8")
    start = source.index('[[package]]\nname = "servo-net"\n')
    end = source.index("\n[[package]]", start + 1)
    block = source[start:end]
    if ' "ignite-network",\n' not in block:
        marker = ' "hyper-util",\n'
        if block.count(marker) != 1:
            raise RuntimeError("Unexpected servo-net lockfile entry")
        lock.write_text(
            source[:start] + block.replace(marker, marker + ' "ignite-network",\n', 1)
            + source[end:], encoding="utf-8",
        )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checkout", type=Path)
    checkout = parser.parse_args().checkout.resolve()
    actual = subprocess.check_output(
        ["git", "-C", str(checkout), "rev-parse", "HEAD"], text=True
    ).strip()
    if actual != REVISION:
        raise SystemExit(f"Expected Servo {REVISION}, got {actual}")
    shell = checkout / "ports" / "servoshell"
    replace_once(
        shell / "desktop" / "headed_window.rs",
        'pub(crate) const INITIAL_WINDOW_TITLE: &str = "Servo";',
        'pub(crate) const INITIAL_WINDOW_TITLE: &str = "Scorch";',
    )
    replace_once(
        shell / "desktop" / "headed_window.rs",
        '.unwrap_or_else(|| INITIAL_WINDOW_TITLE.to_string());',
        '.map(|title| format!("{title} | Scorch"))\n            .unwrap_or_else(|| INITIAL_WINDOW_TITLE.to_string());',
    )
    replace_once(
        shell / "Cargo.toml",
        'FileDescription = "ServoShell"',
        'FileDescription = "Scorch (experimental Servo desktop baseline)"',
    )
    replace_once(
        shell / "Cargo.toml",
        'ProductName = "ServoShell"',
        'ProductName = "Scorch"',
    )
    integrate_ignite(checkout)
    integrate_flow(checkout)
    from ignite_runtime import integrate
    integrate(checkout, replace_once)
    icons = ROOT / "assets" / "icons"
    shutil.copyfile(icons / "png" / "scorch-64.png", checkout / "resources" / "servo_64.png")
    shutil.copyfile(icons / "scorch.ico", checkout / "resources" / "servo.ico")
    print(f"Scorch overlay applied to Servo {actual}")


if __name__ == "__main__":
    main()
