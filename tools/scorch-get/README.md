# scorch-get

A bundled x86-64 command-line downloader for public HTTP and HTTPS links.
The handwritten assembly opens sockets, connects, schedules ranges, validates
responses, streams bytes to disk, retries and saves progress. It calls the
platform socket and file APIs, pthreads and libcurl 7.85+ for name resolution,
HTTP and TLS. It uses the default TLS certificate checks and receives no
browser cookies. Scorch's Blood launcher handles dialogs and process status.

## Build and run

From the repository root on Linux with GCC and the libcurl development package,
or Intel macOS with Clang and a recent libcurl, run

```sh
cc -o scorch-get tools/scorch-get/scorch-get.S -lcurl -pthread
node tools/scorch-get/test.cjs ./scorch-get
./scorch-get 'https://example.org/archive.zip' archive.zip
./scorch-get --resume archive.zip
```

On Windows use the MSYS2 UCRT64 shell and an ASCII destination path.

```sh
pacman -S --needed mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-curl
gcc -o scorch-get.exe tools/scorch-get/scorch-get.S -lcurl -lwinpthread -lws2_32
node tools/scorch-get/test.cjs ./scorch-get.exe
```

Desktop builds run `bash tools/scorch-get/bundle.sh upstream-servo/resources`
before packaging. This stages the helper in the resources/scorch-get
directory, including runtime DLLs on Windows. Source builds also look for
a sibling executable. On Apple Silicon the x86-64 helper requires Rosetta.
Linux uses system libcurl. On Unix, restore execute permission after
extracting a standalone CI artifact.

Use Ctrl+J for up to four files at once per window. Each runs in its own
process. The browser passes the URL over stdin. The assembly helper emits
STATS with bytes written, size, bytes per second and estimated seconds left.
Unknown sizes use zero and unknown times use -1. Rate counts current traffic
only, excluding recovered bytes. Each process uses at most eight sockets for
ranges. Browser downloads use public direct links without cookies.

## Recovery

- Keep both `archive.zip.part` and `archive.zip.scorch` together. The checkpoint
  contains the original and final links, which might contain access tokens.
  Only open your own checkpoints in a directory you control. Files persist in
  Incognito too. The tool never replaces an existing output.
- A successful probe with byte ranges and a strong ETag enables resume.
  Files under 1 MiB use one connection. Larger transfers start with up to
  four. New downloads of at least 16 MiB support up to eight. Older
  checkpoints keep their original range boundaries and four-connection cap.
- The assembly scheduler measures total bytes written in one-second windows.
  When enough ranges are available, it tries doubling the limit, keeping the
  increase only for a gain of at least 10%. Below 2 MiB/s or after a 20% drop,
  it tries halving the limit. It restores the previous limit only if two
  consecutive windows fall below 90% of the rate before the reduction.
  This allows for a brief dip while sockets close. It waits four windows
  between experiments.
  These thresholds are heuristics. Fast transfers might finish before a trial.
- Network failures reduce concurrency. HTTP 429 and 503 also lower the ceiling
  for the rest of the transfer. New connections observe a shared Retry-After
  delay. Delays above 60 seconds stop the transfer for manual resume.
  The current limit appears as LIMIT in the helper log and in Downloads.
  The instantaneous number of sockets falls as ranges finish.
- Each worker syncs data before saving its position about every MiB and at
  completion. A disconnect during transfer triggers up to four retries with
  delays of 2, 4, 8 and 16 seconds. Closing or pausing stops the helper.
  At startup the regular desktop looks for its running jobs under
  `scorch/jobs` in the configuration directory. The helper checks the saved
  destination, original URL and both file identities under the journal lock
  before resuming or removing partial files. A paused job stays paused.
  Incognito keeps its job list separate and skips startup recovery.
  To recover manually, use Resume file with a trusted .scorch checkpoint or
  pass the original output path to `--resume`. Job records contain the source
  URL. Preserve them with the same care as the adjacent .scorch files.
- When the server lacks a strong validator or ignores ranges, the tool uses
  one stream and restarts it from zero. A changed validated resource stops
  recovery. Choose a new destination for the new version.
- An interrupted write since the last checkpoint is fetched again. Checkpoints
  protect against incomplete cursor writes. They do not detect arbitrary disk
  corruption. Check a publisher-provided checksum when available.

## Large-file verification

Run `node tools/scorch-get/large-test.cjs ./scorch-get` from a disk-backed
scratch directory on Linux with fallocate support. This opt-in test streams
21 GiB over loopback, checks each completed extent before reclaiming verified
zero blocks, compares the entire published file and records helper peak RSS.
It fails at 128 MiB of helper RSS. The fixture does not measure browser RAM,
internet throughput or time to download an arbitrary 21 GiB file.
