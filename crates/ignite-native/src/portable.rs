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

// Standalone assembly comparisons explicitly built without the Blood library.
// Keep the same acceptance boundaries as the runtime image plans.
pub(crate) mod geometry {
    use crate::decisions::{
        COPY_MAX, DOUBLE_INPUT_MAX, HALF_MAX, MIN_ROWS, PACK_MAX, PAGE_ROW_MIN, ROW_MIN,
    };

    fn fits(len: usize, row: usize, rows: usize, stride: usize) -> bool {
        stride >= row && len >= row && rows - 1 <= (len - row) / stride
    }

    pub fn copy(src: usize, dst: usize, row: usize, rows: usize, ss: usize, ds: usize) -> bool {
        rows >= MIN_ROWS
            && (ROW_MIN..=COPY_MAX).contains(&row)
            && fits(src, row, rows, ss)
            && fits(dst, row, rows, ds)
    }

    pub fn pack(len: usize, row: usize, rows: usize, stride: usize) -> usize {
        if rows < MIN_ROWS
            || !(ROW_MIN..=PACK_MAX).contains(&row)
            || (row < PAGE_ROW_MIN && stride.is_multiple_of(4096))
            || !fits(len, row, rows, stride)
        {
            return 0;
        }
        row * rows
    }

    pub fn flip(len: usize, width: u32, height: u32) -> usize {
        let Some(stride) = (width as usize).checked_mul(4) else {
            return 0;
        };
        if width < 8 || height < 2 || stride.checked_mul(height as usize) != Some(len) {
            return 0;
        }
        stride
    }

    pub fn scale(len: usize, w: usize, h: usize, half: bool) -> usize {
        if w < 8 || h == 0 {
            return 0;
        }
        if half {
            if w <= HALF_MAX
                && h <= HALF_MAX
                && w.checked_mul(h).and_then(|n| n.checked_mul(16)) == Some(len)
            {
                return len / 4;
            }
        } else if len <= DOUBLE_INPUT_MAX
            && w.checked_mul(h).and_then(|n| n.checked_mul(4)) == Some(len)
        {
            return len * 4;
        }
        0
    }

    pub fn expand(len: usize, channels: usize, multiply: bool) -> usize {
        let min = if multiply && channels == 4 { 32 } else { 64 };
        if !(1..=4).contains(&channels) || !len.is_multiple_of(channels) || len / channels < min {
            return 0;
        }
        (len / channels).checked_mul(4).unwrap_or(0)
    }

    pub fn rgb(len: usize, capacity: usize) -> usize {
        let size = expand(len, 3, false);
        if size <= capacity {
            size
        } else {
            0
        }
    }

    pub fn svg(w: u32, h: u32, alpha: u8) -> usize {
        if alpha != 255 || w > 5000 || h > 5000 || w * h < 8 {
            return 0;
        }
        (w * h * 4) as usize
    }
}
