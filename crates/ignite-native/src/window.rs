// SPDX-License-Identifier: MPL-2.0
//! Per-window storage and the borrowed slice ABI for ignite.window.
use super::ffi::{ignite_window_event, ignite_window_layout, ignite_window_move};
use std::cell::{Cell, RefCell};

use super::ffi::WindowEvent;

#[derive(Default)]
pub struct Window {
    state: Cell<[u64; 5]>,
    panes: RefCell<Vec<[u64; 5]>>,
}

impl Window {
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
        let mut state = self.state.get();
        let mut panes = self.panes.borrow_mut();
        panes.resize(rows.len(), [0; 5]);
        assert!(ignite_window_layout(
            &mut state,
            rows.as_flattened(),
            actions,
            panes.as_flattened_mut(),
            retired
        ));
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
