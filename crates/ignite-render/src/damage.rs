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

#[cfg(not(ignite_blood))]
type Transition = (usize, usize, Damage);

#[derive(Default)]
pub struct Animation {
    #[cfg(ignite_blood)]
    track: ignite_native::portable::FrameTrack,
    #[cfg(not(ignite_blood))]
    previous: Option<usize>,
    // Two-frame loops switch direction on every update. Damage is symmetric.
    #[cfg(not(ignite_blood))]
    pair: Option<Transition>,
    // Only allocate for longer loops. Store rectangles, never pixel buffers.
    #[cfg(not(ignite_blood))]
    history: Vec<Transition>,
}

impl Animation {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    #[cfg(test)]
    fn history_len(&self) -> usize {
        #[cfg(ignite_blood)]
        return self.track.history_len();
        #[cfg(not(ignite_blood))]
        self.history.len()
    }

    /// Reset on descriptor changes or replacement of the backing image.
    #[cfg(ignite_blood)]
    pub fn advance(&mut self, bytes: &[u8], width: i32, height: i32, offset: i32) -> Damage {
        match self.track.advance(bytes, width, height, offset) {
            None => Damage::Full,
            Some([0, 0, 0, 0]) => Damage::Unchanged,
            Some([0, 0, w, h]) if w == width as u32 && h == height as u32 => Damage::Full,
            Some([left, top, right, bottom]) => Damage::Rect {
                left: left as i32,
                top: top as i32,
                right: right as i32,
                bottom: bottom as i32,
            },
        }
    }

    #[cfg(not(ignite_blood))]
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
        if let Some(&(_, _, damage)) = self.history.iter().find(|&&(a, b, _)| a == lo && b == hi) {
            return damage;
        }
        let Some(old) = bytes.get(prev..prev + len) else {
            self.reset();
            return Damage::Full;
        };
        let damage = difference(old, frame, stride);
        if let Some(last) = self.pair.replace((lo, hi, damage)) {
            // Keep at most eight transitions including the inline entry.
            if self.history.len() == 7 {
                self.history.remove(0);
            }
            self.history.push(last);
        }
        damage
    }
}

#[cfg(any(test, not(ignite_blood)))]
fn difference(old: &[u8], new: &[u8], stride: usize) -> Damage {
    let Some([left, top, right, bottom]) = ignite_native::scan::rgba_bounds(old, new, stride)
    else {
        return Damage::Unchanged;
    };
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
    fn frame_edges_match_exact_pixel_bounds() {
        for width in [1, 7, 17, 33, 65, 127, 257] {
            let height = 13;
            let old = vec![0; width * height * 4];
            let mut new = old.clone();
            for x in 0..width {
                let y = width - x - 1;
                let a = (3 * width + x) * 4;
                let b = (8 * width + y) * 4 + 3;
                new[a] = 1;
                new[b] = 2;
                let rect = Damage::Rect {
                    left: x.min(y) as i32,
                    right: x.max(y) as i32 + 1,
                    top: 3,
                    bottom: 9,
                };
                assert_eq!(difference(&old, &new, width * 4), rect);
                new[a] = 0;
                new[b] = 0;
            }
        }
    }

    #[test]
    fn multi_frame_loops_reuse_bounded_damage_and_reset() {
        let mut bytes = vec![0; 12 * 64];
        for i in 0..12 {
            bytes[i * 64 + i * 4] = 255;
        }
        let mut track = Animation::default();
        let mut prev = 0;
        assert_eq!(track.advance(&bytes, 4, 4, 0), Damage::Full);
        for i in [1, 0, 1] {
            track.advance(&bytes, 4, 4, i * 64);
            assert_eq!(track.history_len(), 0);
            prev = i as usize;
        }
        for next in (0..4).cycle().take(20).chain(0..12) {
            let old = &bytes[prev * 64..][..64];
            let new = &bytes[next * 64..][..64];
            let damage = track.advance(&bytes, 4, 4, (next * 64) as i32);
            assert_eq!(damage, difference(old, new, 16));
            assert!(track.history_len() <= 7);
            prev = next;
        }
        assert_eq!(track.history_len(), 7);
        track.reset();
        assert_eq!(track.history_len(), 0);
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
