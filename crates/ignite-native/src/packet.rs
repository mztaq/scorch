// SPDX-License-Identifier: MPL-2.0
//! Owned ABI buffers. All tab and command views borrow the decoded batch.
use super::ffi::{self, DesktopAction, Reply, COMMAND, HEADER, TAB};

pub struct Packet {
    words: super::Words,
    pub(super) text: super::ByteBuffer,
}

pub struct Tab<'a> {
    pub id: u64,
    pub revision: u64,
    pub url: &'a str,
    pub policy: &'a str,
    pub filters: u8,
    pub bounds: [f32; 4],
}

impl Packet {
    pub fn decode(title: &str) -> Option<Self> {
        let size = ffi::ignite_shell_length(title.as_bytes()) as usize;
        if size == 0 {
            return None;
        }
        let body = title.as_bytes().get(title.len().checked_sub(size)?..)?;
        let mut words = super::Words::new(HEADER + 4 * TAB + 4 * COMMAND)?;
        let mut bytes = super::ByteBuffer::new(body.len())?;
        let mut n = ffi::ignite_shell_packet(body, &mut words, &mut bytes) as usize;
        if n > words.len() {
            words.output(n)?;
            n = ffi::ignite_shell_packet(body, &mut words, &mut bytes) as usize;
        }
        if !(HEADER..=words.len()).contains(&n) || !(HEADER..=n).contains(&(words[3] as usize)) {
            return None;
        }
        words.truncate(n);
        std::str::from_utf8(&bytes).ok()?;
        Some(Self { words, text: bytes })
    }

    fn field(&self, span: u64) -> &str {
        let start = (span >> 32) as usize;
        std::str::from_utf8(&self.text[start..start + span as u32 as usize])
            .expect("valid Blood field")
    }

    pub fn sequence(&self) -> u64 {
        self.words[0]
    }

    pub fn settings(&self) -> Option<&[u8]> {
        (self.words[1] != 0).then(|| self.field(self.words[1]).as_bytes())
    }

    pub(super) fn rows(&self) -> &[u64] {
        &self.words[HEADER..self.words[3] as usize]
    }

    pub fn initial_layout(&self) -> bool {
        self.words[2] == ffi::FIRST_LAYOUT
    }

    pub fn layout(&self) -> Option<impl ExactSizeIterator<Item = Tab<'_>>> {
        (self.words[2] != 0).then(|| {
            self.rows().as_chunks::<TAB>().0.iter().map(|r| Tab {
                id: r[0],
                revision: r[1],
                url: self.field(r[2]),
                policy: self.field(r[3]),
                filters: r[4] as u8,
                bounds: std::array::from_fn(|i| f32::from_bits(r[5 + i] as u32)),
            })
        })
    }

    pub fn commands(&self) -> impl Iterator<Item = (DesktopAction, u64, &str)> {
        self.words[self.words[3] as usize..]
            .as_chunks::<COMMAND>()
            .0
            .iter()
            .map(|r| (DesktopAction::from_tag(r[0] as u8), r[1], self.field(r[2])))
    }
}

/// Borrow a Rust buffer for a repeatable Blood text export. A short buffer
/// returns the required byte count without retaining the original pointer.
pub fn read_text(initial: usize, write: impl Fn(&mut [u8]) -> u64) -> Option<String> {
    let mut buf = vec![0; initial];
    let n = write(&mut buf) as usize;
    if n == 0 {
        return None;
    }
    if n > buf.len() {
        buf.resize(n, 0);
        if write(&mut buf) as usize != n {
            return None;
        }
    }
    buf.truncate(n);
    String::from_utf8(buf).ok()
}

impl Reply {
    pub fn encode(self, id: u64, value: &str, title: &str, history: u8) -> String {
        read_text(128 + value.len() + title.len().min(560), |out| {
            ffi::ignite_shell_reply(
                self as u8,
                id,
                value.as_bytes(),
                title.as_bytes(),
                history,
                out,
            )
        })
        .expect("Blood reply UTF-8")
    }
}
