// SPDX-License-Identifier: MPL-2.0
//! Owned ABI buffers. All tab and command views borrow the decoded batch.
use super::ffi::{self, DesktopAction, Reply, COMMAND, HEADER, TAB};

pub struct Packet {
    words: Vec<u64>,
    text: String,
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
        let body = title.strip_prefix(ffi::PACKET_PREFIX)?.as_bytes();
        if body.len() > ffi::PACKET_LIMIT {
            return None;
        }
        let mut words = vec![0; HEADER + 4 * TAB + 4 * COMMAND];
        let mut bytes = vec![0; body.len()];
        let mut n = ffi::ignite_shell_packet(body, &mut words, &mut bytes) as usize;
        if n > words.len() {
            words.resize(n, 0);
            n = ffi::ignite_shell_packet(body, &mut words, &mut bytes) as usize;
        }
        if !(HEADER..=words.len()).contains(&n) || !(HEADER..=n).contains(&(words[3] as usize)) {
            return None;
        }
        words.truncate(n);
        Some(Self {
            words,
            text: String::from_utf8(bytes).ok()?,
        })
    }

    fn field(&self, span: u64) -> &str {
        let start = (span >> 32) as usize;
        &self.text[start..start + span as u32 as usize]
    }

    pub fn sequence(&self) -> u64 {
        self.words[0]
    }

    pub fn settings(&self) -> Option<&[u8]> {
        (self.words[1] != 0).then(|| self.field(self.words[1]).as_bytes())
    }

    pub fn layout(&self) -> Option<impl ExactSizeIterator<Item = Tab<'_>>> {
        (self.words[2] != 0).then(|| {
            self.words[HEADER..self.words[3] as usize]
                .as_chunks::<TAB>()
                .0
                .iter()
                .map(|r| Tab {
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

impl Reply {
    pub fn encode(self, id: u64, value: &str, title: &str, history: u8) -> String {
        let mut buf = vec![0; 128 + value.len() + title.len().min(560)];
        let write = |out: &mut [u8]| {
            ffi::ignite_shell_reply(
                self as u8,
                id,
                value.as_bytes(),
                title.as_bytes(),
                history,
                out,
            ) as usize
        };
        let mut n = write(&mut buf);
        if n > buf.len() {
            buf.resize(n, 0);
            n = write(&mut buf);
        }
        buf.truncate(n);
        String::from_utf8(buf).expect("Blood reply UTF-8")
    }
}
