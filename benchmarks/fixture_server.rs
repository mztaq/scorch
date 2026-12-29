// SPDX-License-Identifier: MPL-2.0
// A deterministic loopback-only fixture server; no third-party dependencies.
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const HTML: &str = include_str!("fixtures/index.html");
const JS: &str = include_str!("fixtures/workload.js");
const CSS: &str = include_str!("fixtures/style.css");
const ATLAS: &str = include_str!("fixtures/atlas.html");
static ASSET_REQUESTS: AtomicUsize = AtomicUsize::new(0);

// A 24-bit BMP exercises RGB expansion without compression variability.
// Odd dimensions force row padding and a partial final SIMD block.
const WIDTH: usize = 1025;
const HEIGHT: usize = 769;
const STRIDE: usize = (WIDTH * 3 + 3) & !3;
const RGB_PAGE: &str = r#"<!doctype html><title>RGB surface</title>
<style>body{margin:0}img{display:block}</style>
<img src="/rgb.bmp" width="1025" height="769" alt="">
<p>Deterministic RGB surface for comparing texture uploads and pixel conversion.</p>"#;

// The harness supplies a tagged RGBA surface, a palette icon and an RGB image.
const IMAGE_PAGE: &str = r#"<!doctype html><title>Image pipeline</title>
<style>body{margin:0;background:white}img{display:block}</style>
<img id="rows" width="513" height="257" alt="">
<div style="display:flex"><img id="palette" width="241" height="73" alt="">
<img id="rgb" width="247" height="73" alt=""></div>
<img src="/blur.svg" width="512" height="280" alt="">
<p>Fixed image surfaces for checking row reconstruction and SVG filters.</p>"#;
const BLUR: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="280">
<defs><filter id="soft" x="0%" y="0%" width="100%" height="100%">
<feGaussianBlur stdDeviation="6"/></filter></defs>
<g filter="url(#soft)"><rect width="512" height="280" fill="#124071"/>
<circle cx="246" cy="129" r="113" fill="#ff9831"/></g></svg>"##;

fn rgb_bitmap() -> &'static [u8] {
    static BMP: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    BMP.get_or_init(|| {
        let size = 54 + HEIGHT * STRIDE;
        let mut data = vec![0; size];
        data[..2].copy_from_slice(b"BM");
        for (offset, value) in [(2, size), (10, 54), (14, 40), (18, WIDTH),
                                (22, HEIGHT), (34, HEIGHT * STRIDE)] {
            data[offset..offset + 4].copy_from_slice(&(value as u32).to_le_bytes());
        }
        data[26] = 1;
        data[28] = 24;
        for (y, row) in data[54..].chunks_exact_mut(STRIDE).enumerate() {
            for (x, bgr) in row[..WIDTH * 3].chunks_exact_mut(3).enumerate() {
                bgr.copy_from_slice(&[(x ^ y) as u8, y as u8, x as u8]);
            }
        }
        data
    })
}

fn route(path: &str) -> (u16, &'static str, Vec<u8>, &'static str) {
    match path.split('?').next().unwrap_or("") {
        "/pipeline" => (200, "text/html; charset=utf-8", IMAGE_PAGE.as_bytes().to_vec(), "no-store"),
        "/blur.svg" => (200, "image/svg+xml", BLUR.as_bytes().to_vec(), "no-store"),
        "/rgb" => (200, "text/html; charset=utf-8", RGB_PAGE.as_bytes().to_vec(), "no-store"),
        "/rgb.bmp" => (200, "image/bmp", rgb_bitmap().to_vec(), "no-store"),
        "/atlas" => (200, "text/html; charset=utf-8", ATLAS.as_bytes().to_vec(), "no-store"),
        "/asset-count" => (200, "text/plain", ASSET_REQUESTS.load(Ordering::Relaxed).to_string().into_bytes(), "no-store"),
        "/" | "/index.html" => (200, "text/html; charset=utf-8", HTML.as_bytes().to_vec(), "no-store"),
        "/workload.js" => (200, "text/javascript; charset=utf-8", JS.as_bytes().to_vec(), "public, max-age=3600"),
        "/style.css" => (200, "text/css; charset=utf-8", CSS.as_bytes().to_vec(), "public, max-age=3600"),
        "/health" => (200, "text/plain", b"ok".to_vec(), "no-store"),
        "/favicon.ico" => (204, "image/x-icon", Vec::new(), "no-store"),
        path if path.starts_with("/asset/") => {
            match path.trim_start_matches("/asset/").parse::<u32>() {
                Ok(n) if n < 16 => {
                    let body = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"32\" height=\"32\"><rect width=\"32\" height=\"32\" fill=\"#{:06x}\"/></svg>", (n * 7919 + 0x123456) & 0xffffff);
                    (200, "image/svg+xml", body.into_bytes(), "public, max-age=3600")
                }
                _ => (404, "text/plain", b"not found".to_vec(), "no-store"),
            }
        }
        _ => (404, "text/plain", b"not found".to_vec(), "no-store"),
    }
}

fn serve(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(&mut stream);
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 { return Ok(()); }
    let mut words = line.split_whitespace();
    let method = words.next().unwrap_or("");
    let path = words.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        return Ok(());
    }
    let mut total = 0usize;
    loop {
        let mut header = String::new();
        let n = reader.read_line(&mut header)?;
        total += n;
        if total > 32768 { return Ok(()); }
        if n == 0 || header == "\r\n" || header == "\n" { break; }
    }
    // Exercise redirect re-admission and delayed response bodies only in
    // the Flow fixture; the stock/text workloads preserve their cache policy.
    if let Some(n) = path.strip_prefix("/flow-redirect/").and_then(|s| s.split('?').next())
        .and_then(|s| s.parse::<u32>().ok()).filter(|n| *n < 16) {
        write!(stream, "HTTP/1.1 302 Found\r\nLocation: /asset/{n}?flow=1\r\nContent-Length: 0\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    }
    let (status, mime, body, cache) = route(path);
    let delayed_asset = status == 200 && path.starts_with("/asset/") && path.ends_with("?flow=1");
    let cache = if delayed_asset { "no-store" } else { cache };
    let reason = match status { 200 => "OK", 204 => "No Content", _ => "Not Found" };
    write!(stream, "HTTP/1.1 {status} {reason}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: {cache}\r\nConnection: close\r\n\r\n", body.len())?;
    if method == "GET" {
        if status == 200 && path.starts_with("/asset/") {
            ASSET_REQUESTS.fetch_add(1, Ordering::Relaxed);
        }
        if delayed_asset {
            // Hold headers and body apart so early permit release is detectable.
            std::thread::sleep(Duration::from_millis(40));
        }
        stream.write_all(&body)?;
    }
    Ok(())
}

fn main() -> std::io::Result<()> {
    let port: u16 = std::env::args().nth(1).unwrap_or_else(|| "0".into()).parse()
        .expect("expected a TCP port");
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let _ = rgb_bitmap(); // Build once before any navigation starts.
    println!("{}", listener.local_addr()?.port());
    std::io::stdout().flush()?;
    // Bounded concurrency avoids creating a thread for every connection.
    let (sender, receiver) = std::sync::mpsc::sync_channel::<TcpStream>(64);
    let receiver = std::sync::Arc::new(std::sync::Mutex::new(receiver));
    for _ in 0..8 {
        let receiver = receiver.clone();
        std::thread::spawn(move || loop {
            let item = receiver.lock().expect("receiver poisoned").recv();
            match item { Ok(stream) => { let _ = serve(stream); }, Err(_) => break }
        });
    }
    for stream in listener.incoming() { sender.send(stream?).map_err(std::io::Error::other)?; }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rgb_bitmap_includes_padding_and_bottom_up_rows() {
        let bytes = route("/rgb.bmp").2;
        assert_eq!(&bytes[..2], b"BM");
        assert_eq!(bytes.len(), 54 + 3076 * 769);
        assert_eq!(u32::from_le_bytes(bytes[2..6].try_into().unwrap()) as usize, bytes.len());
        assert_eq!(&bytes[54 + STRIDE - 1..54 + STRIDE + 3], &[0, 1, 1, 0]);
        assert_eq!(route("/rgb").3, "no-store");
    }
    #[test]
    fn routes_are_deterministic() {
        assert_eq!(route("/health").2, b"ok");
        assert_eq!(route("/asset/2"), route("/asset/2"));
        assert_ne!(route("/asset/2").2, route("/asset/3").2);
        assert_eq!(route("/asset/16").0, 404);
        assert_eq!(route("/../secret").0, 404);
    }
    #[test]
    fn cache_policy_is_explicit() {
        assert_eq!(route("/atlas?visit=1").3, "no-store");
        assert_eq!(route("/asset-count").3, "no-store");
        assert_eq!(route("/asset/1").3, "public, max-age=3600");
        assert_eq!(route("/").3, "no-store");
        assert_eq!(route("/style.css").3, "public, max-age=3600");
        assert_eq!(route("/favicon.ico").0, 204);
    }
}
