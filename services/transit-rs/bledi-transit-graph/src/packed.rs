//! Compact 24-bit unsigned arrays for graph indices.
//!
//! The road graph has 6.3M nodes and 13.1M directed edges: both fit in 24 bits.
//! Storing them in three bytes per entry keeps the graph resident under the
//! memory gate without changing any index semantics.

/// A dense array of `u32` values known to fit in 24 bits, stored as 3 bytes
/// per entry. `get`/`set` panic on out-of-range indices like a `Vec`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct U24 {
    data: Vec<u8>,
}

impl std::fmt::Debug for U24 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("U24").field("len", &self.len()).finish()
    }
}

impl U24 {
    pub fn filled(len: usize, value: u32) -> Self {
        debug_assert!(value <= 0x00FF_FFFF);
        let mut data = vec![0u8; len * 3];
        if value != 0 {
            let bytes = [value as u8, (value >> 8) as u8, (value >> 16) as u8];
            for chunk in data.as_chunks_mut::<3>().0 {
                chunk.copy_from_slice(&bytes);
            }
        }
        Self { data }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.data.len() / 3
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    #[inline]
    pub fn get(&self, index: usize) -> u32 {
        let i = index * 3;
        let b = &self.data[i..i + 3];
        u32::from(b[0]) | (u32::from(b[1]) << 8) | (u32::from(b[2]) << 16)
    }

    #[inline]
    pub fn set(&mut self, index: usize, value: u32) {
        debug_assert!(value <= 0x00FF_FFFF);
        let i = index * 3;
        let b = &mut self.data[i..i + 3];
        b[0] = value as u8;
        b[1] = (value >> 8) as u8;
        b[2] = (value >> 16) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_24_bit_values() {
        let mut arr = U24::filled(3, 0);
        arr.set(0, 0);
        arr.set(1, 0x12_3456);
        arr.set(2, 0xFF_FFFF);
        assert_eq!(arr.len(), 3);
        assert_eq!(arr.get(0), 0);
        assert_eq!(arr.get(1), 0x12_3456);
        assert_eq!(arr.get(2), 0xFF_FFFF);
    }
}
