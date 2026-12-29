# scorch-get

A separate x86-64 command-line downloader for public HTTP and HTTPS links.
The handwritten assembly opens sockets, connects, schedules ranges, validates
responses, streams bytes to disk, retries and saves progress. It calls the
platform socket and file APIs, pthreads and libcurl 7.85+ for name resolution,
HTTP and TLS. It uses the default TLS certificate checks and receives no
browser cookies. Scorch's Rust launcher handles dialogs and process status.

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

The standalone CI binaries need their platform libraries. For Windows, start
the browser from the UCRT64 shell with its runtime DLLs available on PATH.
For Unix downloads from CI, run `chmod +x scorch-get` after extracting.
Place the helper next to the browser executable. The shell looks only there.
Use Ctrl+J to paste a direct link, or right-click a link or image and review
the URL. Choose Save as and a new filename. One transfer runs per window.
Browser launches pass the URL over stdin to keep it out of process listings.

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
  it tries halving the limit and keeps the reduction if at least 90% of
  throughput is retained. It waits four windows between experiments.
  These thresholds are heuristics. Fast transfers might finish before a trial.
- Network failures reduce concurrency. HTTP 429 and 503 also lower the ceiling
  for the rest of the transfer. New connections observe a shared Retry-After
  delay. Delays above 60 seconds stop the transfer for manual resume.
  The current limit appears as LIMIT in the helper log and in Downloads.
  The instantaneous number of sockets falls as ranges finish.
- Each worker syncs data before saving its position about every MiB and at
  completion. A disconnect during transfer triggers up to four retries with
  delays of 2, 4, 8 and 16 seconds. Closing or pausing stops the helper.
  After restarting, choose Resume and select the .scorch file, or use
  `--resume` with the original output path. Recovery is manual after exit.
- When the server lacks a strong validator or ignores ranges, the tool uses
  one stream and restarts it from zero. A changed validated resource stops
  recovery. Choose a new destination for the new version.
- An interrupted write since the last checkpoint is fetched again. Checkpoints
  protect against incomplete cursor writes. They do not detect arbitrary disk
  corruption. Check a publisher-provided checksum when available.
