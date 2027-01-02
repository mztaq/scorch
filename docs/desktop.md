# Scorch desktop

Apply the overlay to a clean checkout at the revision in `engine/servo-revision.txt`.
The desktop requires Blood. Use a [precompiled bundle](#building-without-the-blood-sdk)
or install [Blood 0.0.28](../crates/ignite-native/README.md#blood-backend)
and set `SCORCH_BLOOD=1` on a supported native compiler host.
After installing Servo's Linux prerequisites, run from the Scorch root.

```sh
cargo run -p scorch-overlay -- upstream-servo
(cd upstream-servo && ./mach build --locked --profile production)
(cd upstream-servo && target/production/servoshell)
```

Start without a URL for the Scorch desktop. Set `SCORCH_CLASSIC_UI=1` for
the upstream debugging shell. Explicit URLs, headless and WebDriver sessions
retain the original path. Existing browser benchmarks therefore do not
measure this desktop's overhead.

## Building without the Blood SDK

Get a tested `scorch-blood-<OS>-<ARCH>` artifact from a trusted workflow run
for your checkout. The bundle contains executable code, generated Rust bindings
and the packed UI. Compare `revision.txt` with the workflow checkout and select
the architecture in `target.txt`. A pull request run builds its merge revision.
This checkout requires the `ignite-desktop-v13` ABI. Rebuild older bundles and
regenerate them whenever Blood sources, the generator or packed UI assets change.

| Target | Workflow | Library |
| --- | --- | --- |
| Linux x64 | Rust CI | Static |
| Windows x64 | Rust CI | DLL |
| Linux ARM64 and Apple Silicon | Manual Rust CI | Static |
| Intel macOS | Experimental Servo desktop with Intel enabled | Dylib |

Extract the entire artifact. For a static build from the Scorch root, run
the following before the desktop build above.

```sh
unset SCORCH_BLOOD
export SCORCH_BLOOD_BUNDLE="$HOME/scorch-blood"
cargo test --release --workspace --features scorch-ui/servo-host
```

For Windows PowerShell, set the absolute bundle directory and include its DLL
in the search path for development. Ship the DLL beside the executable.

```powershell
$env:SCORCH_BLOOD_BUNDLE = (Resolve-Path "$HOME/scorch-blood").Path
$env:PATH = "$env:SCORCH_BLOOD_BUNDLE;$env:PATH"
```

For Intel macOS, update the install name to the extracted location and sign
the local copy before linking. The desktop packager relocates it inside the app.

```sh
lib="$SCORCH_BLOOD_BUNDLE/libignite_blood.dylib"
install_name_tool -id "$lib" "$lib"
codesign --force --sign - "$lib"
```

The [standalone runtime](../crates/ignite-native/README.md#standalone-blood-library)
builds directly with Blood. Servo requires its Rust toolchain and the Blood runtime.

## UI and isolation

Each window has an independent [Blood tab registry](../crates/ignite-native/blood/scene.blood).
It keeps each open tab's revision, visibility and content policy. Closing a tab
removes its queued updates. A change to the title, address or load status queues
one update for that tab. The event loop visits only tabs with pending updates.

[Pointer routing](../crates/ignite-native/blood/window.blood) tests visible panes
in layout order. Blood draws the shell first and the panes in reverse order so
the topmost pane receives the click. It clips the frame to the viewport and
computes physical dimensions at the current monitor scale. The host keeps a
reusable buffer for the frame and another for pending updates.

[Shell commands](../crates/ignite-native/blood/commands.blood) map to typed
host actions. Blood checks required IDs and applies the HTTP(S) link policy to
URLs parsed by Servo. Servo owns WebViews, native events and graphics surfaces.

The [packet decoder](../crates/ignite-native/blood/packet.blood) reads the
isolated shell's JSON batches in Blood. Each batch needs a positive integer
sequence. A missing layout keeps the current tabs. An empty layout retires
them. Malformed command IDs never target download zero. Assembly manages
the packet, frame, event and transfer buffers on native builds. The Rust
adapter lends typed rows to the Servo event loop. Blood writes
[replies](../crates/ignite-native/blood/reply.blood) and complete transfer
updates directly. The host passes those messages to the shell without a
second JSON conversion.

The pinned shell loads `crates/scorch-ui/desktop.rs` directly. It embeds the
approved layout, Manrope fonts, icons, Ember Lake artwork and Scorch Rush.
The [shell builder](../crates/ignite-native/blood/shell.blood) escapes window
settings as a JavaScript string before URL encoding them. It uses the same
[encoder](../crates/scorch-ui/codec/url.blood) as the static asset packer.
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
directory in `scorch/desktop-v1.json`. [Blood settings](../crates/ignite-native/blood/settings.blood)
accept JSON objects up to 512 KiB, reject symlinked files on read and replace
the file atomically. Blood binds the window mode and settings directory to one
launcher handle. Linux uses an absolute XDG_CONFIG_HOME or falls back to
`~/.config`. macOS uses `~/Library/Application Support`. Windows supplies the
roaming configuration folder. Private windows skip saved settings and job
recovery. If temporary storage is unavailable, the private window opens with
downloads disabled. Saved URLs sometimes contain sensitive query strings. Notes are temporary. Disable session restore to retain only pinned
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

[Blood launcher policy](../crates/ignite-native/blood/launcher.blood) selects
the bundled helper first, then a copy beside the browser. It checks the
destination and defines the options for the native save and resume dialogs.
[Blood folder lookup](../crates/ignite-native/blood/folders.blood) reads
Windows known folders, macOS home paths and Linux XDG configuration.
On Linux the download directory comes from a quoted XDG_DOWNLOAD_DIR
entry. If lookup fails, the picker uses its default location. Private windows
skip settings lookup. Servo forwards a validated URL and holds one thread-bound
handle per window.

Blood opens the save or checkpoint picker on the desktop thread. Windows
uses the Unicode common dialogs. macOS uses AppKit save and open panels.
Linux loads GTK 3 at runtime and uses KDialog or Zenity if GTK is unavailable.
A cancelled dialog leaves the job list untouched. Blood checks the chosen
path, active transfer limit and window handle again after the dialog closes.
An existing destination is never overwritten. The Windows transfer helper
still requires an ASCII destination.

Blood routes shell commands, validates resize requests and
requires an exact committed host match before site data is cleared.
The [Blood job list](../crates/ignite-native/blood/jobs.blood) scans the
regular window's job directory on startup, ignores malformed entries and
restores at most 64 jobs. Private windows skip the scan. Blood checks for
duplicates, enforces active limits and returns the whole list in one JSON array.
[Native path handling](../crates/ignite-native/blood/launcher.blood) preserves
Windows drive letters and network share roots.
A [Blood worker](../crates/ignite-native/blood/process.blood) runs the assembly
helper and reads bounded progress records from its output pipe. It sends new
URLs over standard input. Regular windows restore running jobs on startup.
Paused jobs stay paused. Scorch skips ambiguous
records with both a running and a paused ticket and leaves both files intact.
[Incognito](../crates/ignite-native/blood/session.blood) uses a separate
temporary job directory and leaves user-selected files on disk. The launching
window removes the temporary profile when it observes the private process exit.
If the parent closes first, the child keeps its profile and the directory
might remain after exit.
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
