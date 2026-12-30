// SPDX-License-Identifier: MPL-2.0
//! Fallbacks for hosts without the Blood toolchain.

pub fn render_workers(limit: usize, cpus: usize) -> usize {
    limit.min(cpus.saturating_sub(1)).max(1)
}

pub fn frame_delay(phase: u64, period: u64) -> u64 {
    (period - phase).max(period / 4)
}

pub fn prepare_palette(rgb: &[u8], alpha: &[u8], palette: &mut [u32]) -> bool {
    for (i, &[r, g, b]) in rgb.as_chunks::<3>().0.iter().enumerate() {
        let a = alpha.get(i).copied().unwrap_or(255);
        let scale = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
        palette[i] = u32::from_le_bytes([scale(r), scale(g), scale(b), a]);
    }
    alpha.iter().all(|&a| a == 255)
}

pub(crate) fn find(data: &[u8], needle: u8) -> Option<usize> {
    data.iter().position(|&b| b == needle)
}

pub(crate) fn html_end(data: &[u8]) -> Option<usize> {
    data.iter()
        .position(|b| b.is_ascii_whitespace() || *b == b'>')
}

pub(crate) fn css_candidate(data: &[u8]) -> bool {
    data.len() >= 128 && !data[..8].eq_ignore_ascii_case(b"@charset")
}

pub(crate) fn edges(a: &[u8], b: &[u8], stride: usize) -> Option<(usize, usize)> {
    if a.len() == stride {
        let first = a.iter().zip(b).position(|(x, y)| x != y)?;
        let last = a.iter().zip(b).rposition(|(x, y)| x != y)?;
        return Some((first, last + 1));
    }
    let (mut left, mut right) = (stride, 0);
    for (old, new) in a.chunks_exact(stride).zip(b.chunks_exact(stride)) {
        if let Some((start, end)) = crate::scan::changed_span(old, new) {
            left = left.min(start);
            right = right.max(end);
            if left == 0 && right == stride {
                break;
            }
        }
    }
    (right != 0).then_some((left, right))
}
