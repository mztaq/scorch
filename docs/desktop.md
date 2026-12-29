# Scorch desktop

Apply the overlay to a clean checkout at the revision in `engine/servo-revision.txt`.
Build the desktop executable in that checkout. On Linux, after installing Servo's
build prerequisites, run from the Scorch root:

```sh
cargo run --locked -p scorch-overlay -- upstream-servo
(cd upstream-servo && ./mach build --locked --profile production)
(cd upstream-servo && target/production/servoshell)
```

Start without a URL for the Scorch desktop. Set `SCORCH_CLASSIC_UI=1` for
the upstream debugging shell. Explicit URLs, headless and WebDriver sessions
retain the original path. Existing browser benchmarks therefore do not
measure this desktop's overhead.

## UI and isolation

The pinned shell loads `crates/scorch-ui/desktop.rs` directly. It embeds the
approved layout, Manrope fonts, icons, Ember Lake artwork and Scorch Rush.
The internal document has a separate delegate, a restrictive content policy,
no user scripts and no site navigation. Only that delegate receives queued
layout updates and commands. Each website has a separate offscreen Servo
WebView. Page titles are untrusted text. Only HTTP(S) addresses without
credentials are accepted. Site-initiated windows, downloads and permission prompts
are restricted in this experimental shell.

The address bar and new tab field accept URLs and queries. Use !g, !b,
!d, !w or !y to override the search engine. Right-click a tab for controls.
Split view opens Notes or another tab alongside the current page. Drag the
divider to resize. The sidebar opens independent web views. The command
bar defaults to Ctrl+K. Theme, shortcuts, pinned tabs, optional screen time,
session URLs and bookmarks are saved locally under the OS configuration
directory in `scorch/desktop-v1.json`. Saved URLs may contain sensitive query
strings. Notes are temporary. Disable session restore to retain only pinned
tabs. The three profiles separate UI settings and tabs but **share Servo site
data**. Clearing a site affects its cookies, local and session storage across
regular profiles. Autofill and password storage remain unavailable.

New Incognito window (Ctrl+Shift+N or Command+Shift+N) starts a separate process with temporary site storage
and its own configuration directory. It skips reading and saving regular
Scorch settings, opens one blank tab and disables screen time. Close the window
to end the session. A crash or closing the parent first might leave a temporary
directory behind. Files you save and download checkpoints stay on disk.

## Downloads

Desktop packages include [scorch-get](../tools/scorch-get/README.md) in the
browser resources. Ctrl+J opens Downloads. Right-click a link or image,
click a web download link, or enter a public HTTP(S) URL. Scorch offers
top-level GET attachments, binary responses, explicit download anchors and
buttons with a data-download-url attribute. Check the URL and choose Save as.
A page never chooses the path or starts the helper. Links requiring cookies,
POST responses and page-local blob URLs are unsupported.

Up to four files run together per window. Each file shows its own progress,
transfer rate, estimated time left when known and connection limit. Pause
keeps progress. Cancel asks before deleting the verified partial files. Open
folder opens the destination directory. Scorch never launches saved files.

Regular windows restore running jobs on startup. Paused jobs stay paused.
Incognito uses a temporary job list and leaves user-selected files on disk.
Use Resume file with an existing .scorch checkpoint for manual recovery.
Checkpoints and job records contain URLs, including sensitive query strings.
Resume requires byte ranges and a strong ETag. Other transfers restart at
zero. The assembly helper targets x86-64. Apple Silicon needs Rosetta.

## Experimental boundaries

- The resource callback filters a small set of ad and tracker hosts. It is not
  comprehensive tracking protection. Third-party cookie controls are pending.
- Gaming Mode pauses background HTML media. Hotspot mode limits selected
  video requests and media preload. Volume, reader view and spoiler filtering
  operate on the loaded document and may miss frames or dynamic content.
- Developer viewports use page layout bounds, without device or Safari emulation.
  The camera preview is a test pattern. Print requests depend on Servo's print
  support.
- Native device drivers, per-site permission
  grants, per-tab resource accounting and direct browser migration are pending.
  Bookmarks import from pasted URLs. Some sites require unsupported media or
  authentication features.
- Site surfaces use rectangular GL blits. Narrow screens, native window controls,
  popovers, IME, touch and assistive technologies still need platform testing.

## Checks

```sh
node --test crates/scorch-ui/desktop/test.cjs
node crates/scorch-ui/desktop/browser-test.cjs
cargo test -p scorch-ui
bash tools/scorch-get/bundle.sh upstream-servo/target/production/resources
cp upstream-servo/target/production/resources/scorch-get/scorch-get upstream-servo/target/production/
(cd upstream-servo && xvfb-run -a node ../crates/scorch-ui/desktop/smoke.cjs target/production/servoshell)
```

The Node unit tests use a minimal DOM double. The browser test runs the embedded
shell in headless Chrome (set `CHROME_BIN` to override `google-chrome`), checks
startup and toolbar hit targets at four window sizes, and exercises settings,
bookmarks, split view and untrusted page titles. It does not load live websites.
The Linux smoke test starts
the native shell in a temporary configuration directory, checks that a private window skips regular tabs and settings, then restores a loopback
page, checks the live viewport and settings persistence, verifies attachment handoff and restores only a running download. The
fixture's title resembles a close command and must not be acted upon.
