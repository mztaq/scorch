// SPDX-License-Identifier: MPL-2.0
//! Per-window storage and the borrowed slice ABI for ignite.window.
use super::ffi::{ignite_window_event, ignite_window_layout, ignite_window_move};
use std::cell::{Cell, RefCell};

use super::ffi::{self, Transfer, TransferEvent, WindowEvent};

pub enum Navigation<'a> {
    Deny,
    Allow,
    Offer(&'a str),
}

#[derive(Default)]
pub struct Window {
    state: Cell<[u64; 5]>,
    panes: RefCell<Vec<[u64; 5]>>,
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

    pub fn layer(rect: [f32; 4], bounds: [f32; 4], scale: f32) -> Option<([f32; 4], u32, u32)> {
        let mut words = [0; 9];
        words[..4].copy_from_slice(&rect.map(f32::to_bits));
        words[4..8].copy_from_slice(&bounds.map(f32::to_bits));
        words[8] = scale.to_bits();
        ffi::ignite_window_layer(&mut words).then(|| {
            (
                std::array::from_fn(|i| f32::from_bits(words[i])),
                words[4],
                words[5],
            )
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

    pub fn layout(&self, rows: &[[u64; 8]], actions: &mut [u8], retired: &mut [u64]) {
        self.reconcile(actions, |state, actions, panes| {
            ignite_window_layout(state, rows.as_flattened(), actions, panes, retired)
        });
    }

    pub fn batch(
        &self,
        packet: &super::Packet,
        observed: &[[u64; 2]],
        retired: &mut [u64],
    ) -> Vec<u8> {
        let mut actions = vec![0; observed.len()];
        self.reconcile(&mut actions, |state, actions, panes| {
            ffi::ignite_window_batch(
                state,
                packet.rows(),
                observed.as_flattened(),
                actions,
                panes,
                retired,
            )
        });
        actions
    }

    fn reconcile(
        &self,
        actions: &mut [u8],
        apply: impl FnOnce(&mut [u64], &mut [u8], &mut [u64]) -> bool,
    ) {
        let mut state = self.state.get();
        let mut panes = self.panes.borrow_mut();
        panes.resize(actions.len(), [0; 5]);
        assert!(apply(&mut state, actions, panes.as_flattened_mut()));
        self.state.set(state);
    }

    pub fn motion(&self, x: f64, y: f64, scale: f32) -> (f64, f64) {
        let mut state = self.state.get();
        let mut point = [x.to_bits(), y.to_bits(), f64::from(scale).to_bits()];
        assert!(ignite_window_move(
            &mut state,
            self.panes.borrow().as_flattened(),
            &mut point
        ));
        self.state.set(state);
        (f64::from_bits(point[0]), f64::from_bits(point[1]))
    }
}
