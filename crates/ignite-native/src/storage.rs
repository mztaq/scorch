// SPDX-License-Identifier: MPL-2.0
//! Scratch arrays passed synchronously to Blood. The assembler owns both
//! allocation and release. Never turn its pointer into a Vec or String.
use std::ops::{Deref, DerefMut};

#[cfg(ignite_storage)]
#[repr(C)]
#[derive(Default)]
struct Owner {
    ptr: *mut u8,
    bytes: usize,
}

#[cfg(ignite_storage)]
unsafe extern "C" {
    fn scorch_storage(owner: &mut Owner, bytes: usize) -> i32;
}

#[cfg(ignite_storage)]
impl Drop for Owner {
    fn drop(&mut self) {
        // SAFETY: exclusive, live descriptor. Zero releases and clears it.
        unsafe {
            scorch_storage(self, 0);
        }
    }
}

// The constructor is limited to zero-valid, plain integer elements. No
// references survive a mutable borrow, and the owner is never cloned.
#[derive(Default)]
pub struct Buffer<T> {
    #[cfg(ignite_storage)]
    owner: Owner,
    #[cfg(not(ignite_storage))]
    data: Vec<T>,
    len: usize,
    marker: std::marker::PhantomData<T>,
}

impl<T> Buffer<T> {
    pub fn truncate(&mut self, n: usize) {
        self.len = self.len.min(n);
    }
}

macro_rules! storage {
    ($element:ty) => {
        impl Buffer<$element> {
            /// Grow or reuse an output slice. Contents are unspecified until
            /// written. On allocation failure the old slice is unchanged.
            pub fn output(&mut self, n: usize) -> Option<&mut [$element]> {
                if n > isize::MAX as usize / size_of::<$element>() {
                    return None;
                }
                #[cfg(ignite_storage)]
                if n > self.owner.bytes / size_of::<$element>() {
                    // SAFETY: exclusive owner, nonzero size checked above.
                    let ok = unsafe { scorch_storage(&mut self.owner, n * size_of::<$element>()) };
                    if ok == 0 {
                        return None;
                    }
                }
                #[cfg(not(ignite_storage))]
                if n > self.data.len() {
                    self.data.try_reserve_exact(n - self.data.len()).ok()?;
                    self.data.resize(n, 0);
                }
                self.len = n;
                Some(self)
            }

            pub fn new(n: usize) -> Option<Self> {
                let mut buf = Self::default();
                buf.output(n)?;
                Some(buf)
            }
        }

        impl Deref for Buffer<$element> {
            type Target = [$element];
            fn deref(&self) -> &Self::Target {
                #[cfg(ignite_storage)]
                {
                    if self.len == 0 {
                        return &[];
                    }
                    // SAFETY: calloc provides initialized, suitably aligned
                    // storage. Only output can extend the checked length.
                    unsafe { std::slice::from_raw_parts(self.owner.ptr.cast(), self.len) }
                }
                #[cfg(not(ignite_storage))]
                {
                    &self.data[..self.len]
                }
            }
        }

        impl DerefMut for Buffer<$element> {
            fn deref_mut(&mut self) -> &mut Self::Target {
                #[cfg(ignite_storage)]
                {
                    if self.len == 0 {
                        return &mut [];
                    }
                    // SAFETY: same bounds as deref, with an exclusive borrow.
                    unsafe { std::slice::from_raw_parts_mut(self.owner.ptr.cast(), self.len) }
                }
                #[cfg(not(ignite_storage))]
                {
                    &mut self.data[..self.len]
                }
            }
        }
    };
}
storage!(u8);
storage!(u64);

#[test]
fn storage_reuses_capacity_and_rejects_overflow_without_losing_the_owner() {
    let mut buf = Buffer::<u64>::new(0).unwrap();
    assert!(buf.is_empty());
    for n in [1, 7, 8, 4099, 65537] {
        let words = buf.output(n).unwrap();
        words[n - 1] = n as u64;
        let ptr = words.as_ptr();
        assert!(buf.output(usize::MAX).is_none());
        assert_eq!(buf[n - 1], n as u64);
        buf.truncate(0);
        assert_eq!(buf.output(n).unwrap().as_ptr(), ptr);
    }
    let mut bytes = Buffer::<u8>::new(23).unwrap();
    bytes.fill(255);
    assert!(bytes.output(usize::MAX).is_none());
    assert_eq!(&bytes[..], &[255; 23]);
}
