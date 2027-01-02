// SPDX-License-Identifier: MPL-2.0
//! Per-window storage and the borrowed slice ABI for ignite.window.
use super::ffi::{ignite_window_event, ignite_window_move};
use std::cell::{Cell, RefCell};

use super::ffi::{self, Transfer, TransferEvent, WindowEvent};

pub enum Navigation<'a> {
    Deny,
    Allow,
    Offer(&'a str),
}

pub struct Window {
    handle: u64,
    state: Cell<[u64; 5]>,
    frame: RefCell<super::Words>,
    updates: RefCell<super::Words>,
    // The Blood registry and Servo views share one event-loop thread.
    thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

impl Default for Window {
    fn default() -> Self {
        let handle = ffi::ignite_window_new();
        assert_ne!(handle, 0, "Blood window initialization failed");
        Self {
            handle,
            state: Cell::default(),
            frame: RefCell::default(),
            updates: RefCell::default(),
            thread: std::marker::PhantomData,
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        ffi::ignite_window_free(self.handle);
    }
}

impl Window {
    pub fn navigation<'a>(
        url: &'a str,
        scheme: &str,
        host: Option<&str>,
        credentials: bool,
    ) -> Navigation<'a> {
        match ffi::ignite_desktop_navigation(url, scheme, host.unwrap_or_default(), credentials) {
            1 => Navigation::Allow,
            2 => url
                .get(ffi::SAVE_OFFSET..)
                .map_or(Navigation::Deny, Navigation::Offer),
            _ => Navigation::Deny,
        }
    }

    pub fn external(scheme: &str, host: Option<&str>, credentials: bool) -> bool {
        ffi::ignite_desktop_external(scheme, host.unwrap_or_default(), credentials)
    }

    pub fn paint(
        &self,
        bounds: [f32; 4],
        scale: f32,
        mut draw: impl FnMut(u64, [f32; 4], u32, u32),
    ) {
        let [x, y, right, bottom] = bounds.map(f32::to_bits);
        let viewport = [x, y, right, bottom, scale.to_bits()];
        let Ok(mut frame) = self.frame.try_borrow_mut() else {
            return;
        };
        let Some(size) = (self.state.get()[4] as usize)
            .checked_add(1)
            .and_then(|n| n.checked_mul(ffi::FRAME))
        else {
            return;
        };
        let Some(out) = frame.output(size) else {
            return;
        };
        let count = ffi::ignite_window_frame(self.handle, &viewport, out);
        for row in &out.as_chunks::<{ ffi::FRAME }>().0[..count as usize] {
            let edges = std::array::from_fn(|i| f32::from_bits(row[i + 1] as u32));
            draw(row[0], edges, row[5] as u32, row[6] as u32);
        }
    }

    pub fn notify(&self, id: u64, complete: bool) {
        ffi::ignite_window_notify(self.handle, id, complete);
    }

    pub fn updates(&self, mut visit: impl FnMut(u64, bool, bool)) {
        let Ok(mut rows) = self.updates.try_borrow_mut() else {
            return;
        };
        let read = |out: &mut [u64]| ffi::ignite_window_drain(self.handle, out) as usize;
        let n = read(&mut rows);
        if n > rows.len() / 2 {
            let Some(out) = n.checked_mul(2).and_then(|size| rows.output(size)) else {
                return;
            };
            assert_eq!(read(out), n);
        }
        for &[id, flags] in &rows.as_chunks::<2>().0[..n] {
            visit(id, flags & ffi::CHANGED != 0, flags & ffi::APPLY != 0);
        }
    }

    pub fn script(&self, id: u64, adapter: &str) -> Option<String> {
        super::read_text(adapter.len() + 256, |out| {
            ffi::ignite_window_script(self.handle, id, adapter.as_bytes(), out)
        })
    }

    pub fn save_settings(dir: &str, private: bool, data: &[u8]) -> bool {
        ffi::ignite_settings_save(dir.as_bytes(), private, data)
    }

    pub fn load_settings(dir: &str, private: bool) -> String {
        let mut bytes = vec![0; ffi::SETTINGS_LIMIT + 64];
        let n = ffi::ignite_settings_load(dir.as_bytes(), private, &mut bytes);
        bytes.truncate(n as usize);
        String::from_utf8(bytes).expect("Blood settings UTF-8")
    }

    pub fn transfer(job: &mut Transfer, event: TransferEvent, line: &[u8]) -> bool {
        ffi::ignite_transfer_event(job, event as u8, line)
    }

    pub fn focus(&self) -> u64 {
        self.state.get()[0]
    }
    pub fn pointer(&self) -> u64 {
        self.state.get()[1]
    }
    pub fn active(&self) -> bool {
        self.state.get()[2] != 0
    }

    pub fn event(&self, event: WindowEvent) {
        let mut state = self.state.get();
        assert!(ignite_window_event(&mut state, event as u8));
        self.state.set(state);
    }

    /// Entry flags mark URLs accepted by Servo. Blood replaces them with view actions.
    pub fn batch(&self, packet: &super::Packet, actions: &mut [u8], retired: &mut [u64]) {
        let mut state = self.state.get();
        assert!(ffi::ignite_window_batch(
            self.handle,
            &mut state,
            packet.rows(),
            &packet.text,
            actions,
            retired
        ));
        self.state.set(state);
    }

    pub fn motion(&self, x: f64, y: f64, scale: f32) -> (f64, f64) {
        let mut state = self.state.get();
        let mut point = [x.to_bits(), y.to_bits(), f64::from(scale).to_bits()];
        assert!(ignite_window_move(self.handle, &mut state, &mut point));
        self.state.set(state);
        (f64::from_bits(point[0]), f64::from_bits(point[1]))
    }
}
