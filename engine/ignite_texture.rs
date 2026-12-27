// SPDX-License-Identifier: MPL-2.0
//! The cache entry owns exactly the same immutable bytes as Servo's original.
//! Track the descriptor and up to eight reversible transitions without pixel copies.
use std::sync::{Arc, Once, OnceLock};

use euclid::{Box2D, Point2D};
use ignite_render::damage::{Animation, Damage};
use webrender_api::{DirtyRect, ImageDescriptor, ImageFormat, units::ImageDirtyRect};

pub(crate) struct AnimatedTexture {
    pub(crate) bytes: Arc<Vec<u8>>,
    layout: Option<ImageDescriptor>,
    track: Animation,
}

impl AnimatedTexture {
    pub(crate) fn new(bytes: Arc<Vec<u8>>, desc: ImageDescriptor) -> Self {
        let mut entry = Self { bytes, layout: None, track: Animation::default() };
        let _ = entry.update(desc);
        entry
    }

    pub(crate) fn invalidate(&mut self) {
        self.layout = None;
        self.track.reset();
    }

    pub(crate) fn update(&mut self, desc: ImageDescriptor) -> Option<ImageDirtyRect> {
        static ENABLED: OnceLock<bool> = OnceLock::new();
        let enabled = ENABLED.get_or_init(|| {
            !ignite_render::reference() &&
                std::env::var_os("SCORCH_EXPERIMENTAL_DAMAGE").is_none_or(|v| v == "1")
        });
        if !*enabled || desc.stride.is_some() ||
            !matches!(desc.format, ImageFormat::RGBA8 | ImageFormat::BGRA8)
        {
            self.invalidate();
            return Some(DirtyRect::All);
        }
        let layout = ImageDescriptor { offset: 0, ..desc };
        if self.layout.replace(layout) != Some(layout) {
            self.track.reset();
        }
        match self.track.advance(&self.bytes, desc.size.width, desc.size.height, desc.offset) {
            Damage::Full => Some(DirtyRect::All),
            Damage::Unchanged => None,
            Damage::Rect { left, top, right, bottom } => {
                static PROOF: Once = Once::new();
                PROOF.call_once(|| {
                    if std::env::var_os("SCORCH_BENCH_RENDER").is_some() {
                        eprintln!("Scorch texture damage: {left},{top},{right},{bottom}");
                    }
                });
                Some(DirtyRect::Partial(Box2D::new(
                    Point2D::new(left, top), Point2D::new(right, bottom),
                )))
            },
        }
    }
}
