//! Graph loading for the transit service (R1 scaffold).
//!
//! Files are loaded with `memmap2`, never decompressed at startup. The real
//! CSR graph port arrives in R5; this module only proves the loader path.

use std::path::Path;

/// Map a graph file with memmap2 and return its length in bytes.
pub fn mapped_len(path: &Path) -> std::io::Result<u64> {
    let file = std::fs::File::open(path)?;
    let mmap = unsafe { memmap2::Mmap::map(&file)? };
    Ok(mmap.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_a_real_file() {
        let dir = std::env::temp_dir().join(format!("bledi-map-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("g.bin");
        std::fs::write(&p, b"hello").unwrap();
        assert_eq!(mapped_len(&p).unwrap(), 5);
        let _ = std::fs::remove_file(p);
    }
}
