// SPDX-License-Identifier: MPL-2.0
//! Accelerate decoded image preparation and batch WebRender notifications.

pub mod convert;
pub mod damage;
pub mod pacing;

use std::collections::HashMap;
use std::hash::Hash;

/// The headless comparison runs scalar RGBA and Servo fallbacks in a separate process.
pub fn reference() -> bool {
    static REFERENCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *REFERENCE.get_or_init(|| {
        let mode = std::env::var("SCORCH_BENCH_RENDER").unwrap_or_default();
        if matches!(mode.as_str(), "reference" | "optimized") {
            eprintln!("Scorch Render benchmark: {mode}");
        }
        mode == "reference"
    })
}

/// Preserve Servo's assertion for malformed input and its reference path.
pub fn premultiply_rgba8(pixels: &mut [u8], scalar: impl FnOnce(&mut [u8]) -> bool) -> bool {
    if !pixels.len().is_multiple_of(4) {
        return scalar(pixels);
    }
    if reference() {
        if pixels.len() >= 128 {
            report_pixels("scalar");
        }
        #[cfg(ignite_blood)]
        return ignite_native::portable::reference_transform(pixels, None)
            .expect("complete RGBA pixels");
        #[cfg(not(ignite_blood))]
        return scalar(pixels);
    }
    if pixels.len() >= 128 && ignite_native::pixels::supported() {
        let (blocks, tail) = pixels.as_chunks_mut::<32>();
        if let Some(opaque) = ignite_native::premultiply_rgba8_blocks(blocks) {
            report_pixels(if ignite_native::neon_available() {
                "neon"
            } else {
                "avx2"
            });
            // Always write the tail, even when the prefix is translucent.
            return finish_pixels(tail, None, scalar) && opaque;
        }
    }
    if pixels.len() >= 128 {
        report_pixels(if cfg!(ignite_blood) {
            "blood"
        } else {
            "scalar"
        });
    }
    finish_pixels(pixels, None, scalar)
}

// A portable build submits the entire slice in one call. Assembly leaves
// at most seven pixels. Standalone builds still use the supplied decoder.
fn finish_pixels(
    data: &mut [u8],
    op: Option<convert::Transform>,
    scalar: impl FnOnce(&mut [u8]) -> bool,
) -> bool {
    #[cfg(ignite_blood)]
    if data.is_empty() {
        return true;
    } else if let Some(opaque) = ignite_native::portable::transform_pixels(data, op) {
        return opaque;
    }
    #[cfg(not(ignite_blood))]
    let _ = op;
    scalar(data)
}

fn report_pixels(backend: &str) {
    static LOG: std::sync::Once = std::sync::Once::new();
    LOG.call_once(|| {
        if std::env::var_os("SCORCH_BENCH_RENDER").is_some() {
            eprintln!("Scorch RGBA8 backend: {backend}");
        }
    });
}

/// All frames must still be acknowledged upstream, including non-damaging frames.
/// Each painter gets one notification with the union of the repaint flags.
pub struct FrameBatch<K> {
    first: Option<(K, bool)>,
    others: HashMap<K, bool>,
}

impl<K: Eq + Hash> Default for FrameBatch<K> {
    fn default() -> Self {
        Self {
            first: None,
            others: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash> FrameBatch<K> {
    #[inline]
    pub fn record(&mut self, painter: K, repaint: bool) {
        match &mut self.first {
            None => self.first = Some((painter, repaint)),
            Some((key, flag)) if *key == painter => *flag |= repaint,
            Some(_) => *self.others.entry(painter).or_default() |= repaint,
        }
    }

    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (&K, &bool)> {
        self.first.iter().map(|(k, v)| (k, v)).chain(&self.others)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_painter_keeps_screenshot_signal_without_allocating() {
        let mut batch = FrameBatch::default();
        assert_eq!(batch.iter().count(), 0);
        for _ in 0..1000 {
            batch.record(7, false);
        }
        assert_eq!(batch.iter().next(), Some((&7, &false)));
        batch.record(7, true);
        batch.record(7, false);
        assert_eq!(batch.iter().next(), Some((&7, &true)));
        assert_eq!(batch.others.capacity(), 0);
    }

    #[test]
    fn matches_original_batch_for_every_prefix() {
        for count in [1, 2, 3, 8, 64] {
            let mut batch = FrameBatch::default();
            let mut reference = HashMap::new();
            for i in 0..512 {
                let key = i * 17 % count;
                let dirty = i % 7 == 3;
                batch.record(key, dirty);
                *reference.entry(key).or_insert(false) |= dirty;
                assert_eq!(batch.iter().count(), reference.len());
                for (k, v) in batch.iter() {
                    assert_eq!(reference.get(k), Some(v));
                }
            }
        }
    }
}
