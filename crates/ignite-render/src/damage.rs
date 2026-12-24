// SPDX-License-Identifier: MPL-2.0
//! Damage for two tightly packed frames of the same immutable animated image.
//! Each track belongs to exactly one WebRender image key and backing allocation.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Damage {
    Full,
    Unchanged,
    /// Pixel coordinates with exclusive right and bottom edges.
    Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    },
}

#[derive(Default)]
pub struct Animation {
    previous: Option<usize>,
    // Two-frame loops switch direction on every update. Damage is symmetric.
    pair: Option<(usize, usize, Damage)>,
}

impl Animation {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Reset on descriptor changes or replacement of the backing image.
    pub fn advance(&mut self, bytes: &[u8], width: i32, height: i32, offset: i32) -> Damage {
        // Bound CPU work on the paint thread. Large or malformed inputs stay
        // on WebRender's original full upload path.
        let area = i64::from(width) * i64::from(height);
        if width <= 0 || height <= 0 || offset < 0 || area > 1_048_576 {
            self.reset();
            return Damage::Full;
        }
        let stride = width as usize * 4;
        let len = stride * height as usize;
        let next = offset as usize;
        let Some(frame) = bytes.get(next..next + len) else {
            self.reset();
            return Damage::Full;
        };
        let Some(prev) = self.previous.replace(next) else {
            return Damage::Full;
        };
        if prev == next {
            return Damage::Unchanged;
        }
        let (lo, hi) = (prev.min(next), prev.max(next));
        if let Some((a, b, damage)) = self.pair {
            if a == lo && b == hi {
                return damage;
            }
        }
        let Some(old) = bytes.get(prev..prev + len) else {
            self.pair = None;
            return Damage::Full;
        };
        let damage = difference(old, frame, stride);
        self.pair = Some((lo, hi, damage));
        damage
    }
}

fn difference(old: &[u8], new: &[u8], stride: usize) -> Damage {
    let mut left = stride;
    let mut right = 0;
    let mut top = usize::MAX;
    let mut bottom = 0;
    let rows = old.chunks_exact(stride).zip(new.chunks_exact(stride));
    for (y, (a, b)) in rows.enumerate() {
        if a == b {
            continue;
        }
        top = top.min(y);
        bottom = y + 1;
        // The middle of an already-dirty row needs no further inspection.
        if left > 0 {
            if let Some(x) = a[..left].iter().zip(b).position(|(p, q)| p != q) {
                left = x;
            }
        }
        if right < stride {
            let mut suffix = a[right..].iter().zip(&b[right..]);
            if let Some(x) = suffix.rposition(|(p, q)| p != q) {
                right += x + 1;
            }
        }
    }
    if bottom == 0 {
        return Damage::Unchanged;
    }
    let left = left / 4;
    let right = right.div_ceil(4);
    if (right - left) * (bottom - top) * 4 == old.len() {
        return Damage::Full;
    }
    Damage::Rect {
        left: left as i32,
        top: top as i32,
        right: right as i32,
        bottom: bottom as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounding_box_reconstructs_every_changed_frame() {
        for width in 1..=17 {
            let len = width * 9 * 4;
            for seed in 0..64 {
                let mut bytes = vec![0; len * 2];
                for n in 0..seed % 11 {
                    bytes[len + (seed * 17 + n * 37) % len] = 88;
                }
                let mut state = Animation::default();
                let mut advance = |offset| state.advance(&bytes, width as i32, 9, offset);
                assert_eq!(advance(0), Damage::Full);
                let diff = advance(len as i32);
                assert_eq!(advance(0), diff);
                assert_eq!(advance(0), Damage::Unchanged);
                let mut copy = vec![0; len];
                match diff {
                    Damage::Full => copy.copy_from_slice(&bytes[len..]),
                    Damage::Unchanged => {}
                    Damage::Rect {
                        left,
                        top,
                        right,
                        bottom,
                    } => {
                        for y in top..bottom {
                            for x in left..right {
                                let i = (y as usize * width + x as usize) * 4;
                                copy[i..i + 4].copy_from_slice(&bytes[len + i..len + i + 4]);
                            }
                        }
                    }
                }
                assert_eq!(copy, bytes[len..]);
            }
        }
    }

    #[test]
    fn gif_patch_and_reverse_transition_are_exact() {
        let size = 128 * 128 * 4;
        let mut bytes = vec![0; 2 * size];
        for y in 32..48 {
            let index = size + 4 * (128 * y + 32);
            bytes[index..index + 64].fill(255);
        }
        let rect = Damage::Rect {
            left: 32,
            top: 32,
            right: 48,
            bottom: 48,
        };
        let mut track = Animation::default();
        assert_eq!(track.advance(&bytes, 128, 128, 0), Damage::Full);
        assert_eq!(track.advance(&bytes, 128, 128, size as i32), rect);
        assert_eq!(track.advance(&bytes, 128, 128, 0), rect);
    }

    #[test]
    fn invalid_or_replaced_frames_invalidate_history() {
        let mut state = Animation::default();
        let bytes = [0; 32];
        assert_eq!(state.advance(&bytes, 2, 2, 0), Damage::Full);
        assert_eq!(state.advance(&bytes, 2, 2, 16), Damage::Unchanged);
        for (w, h, offset) in [(2, 2, 17), (2, 2, -1), (0, 4, 0), (i32::MAX, i32::MAX, 0)] {
            assert_eq!(state.advance(&bytes, w, h, offset), Damage::Full);
            assert_eq!(state.advance(&bytes, 2, 2, 0), Damage::Full);
        }
        state.reset();
        assert_eq!(state.advance(&bytes, 2, 2, 0), Damage::Full);
    }
}
