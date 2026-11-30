// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bound the compressed and decompressed buffers of a private worker frame.

use std::io::{self, Read, Write};

// A frame is 9 to 16 times the Rust source it covers (6.8 MB: 59 MiB; 5.8 MB of `std`: 86 MiB) and the
// scan budget is 64 MiB of source. A lower ceiling refuses projects that the linked collector scanned.
// Neither side reserves the length of a header: the buffers grow with the bytes that arrive.
pub(super) const MAX_FRAME: usize = 1 << 30;
// Explicit ceiling on decompressed JSON bytes so a corrupt compressed frame cannot expand unboundedly.
pub(super) const MAX_DECOMPRESSED_FRAME: u64 = 2 << 30;

pub(super) struct BoundedReader<R> {
    pub(super) inner: R,
    pub(super) remaining: u64,
}

impl<R: Read> Read for BoundedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buf)?;
        let used = u64::try_from(count).unwrap_or(u64::MAX);
        if used > self.remaining {
            return Err(io::Error::other("worker frame exceeds decompressed limit"));
        }
        self.remaining -= used;
        Ok(count)
    }
}

#[derive(Default)]
pub(super) struct Frame(pub(super) Vec<u8>);
impl Write for Frame {
    fn write(&mut self, part: &[u8]) -> io::Result<usize> {
        if part.len() > MAX_FRAME.saturating_sub(self.0.len()) {
            return Err(io::Error::other("worker frame exceeds 1 GiB"));
        }
        self.0.extend_from_slice(part);
        Ok(part.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
