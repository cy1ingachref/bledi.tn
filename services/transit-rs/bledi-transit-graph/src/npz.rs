//! Minimal NumPy `.npz` reader for numeric arrays.
//!
//! An `.npz` is a zip archive of `.npy` members. Only the subset the rail graph
//! ships is supported: little-endian numeric dtypes in C order. Object arrays
//! (pickled names) are deliberately unsupported; the geometry layer does not
//! need them.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

/// One numeric array decoded from an `.npy` member.
#[derive(Debug, Clone)]
pub enum NpyData {
    F64(Vec<f64>),
    F32(Vec<f32>),
    I32(Vec<i32>),
    U16(Vec<u16>),
    U8(Vec<u8>),
}

#[derive(Debug, Clone)]
pub struct NpyArray {
    pub shape: Vec<usize>,
    pub data: NpyData,
}

impl NpyArray {
    pub fn as_f64(&self) -> Option<&[f64]> {
        match &self.data {
            NpyData::F64(values) => Some(values),
            _ => None,
        }
    }

    pub fn as_f32(&self) -> Option<&[f32]> {
        match &self.data {
            NpyData::F32(values) => Some(values),
            _ => None,
        }
    }

    pub fn as_i32(&self) -> Option<&[i32]> {
        match &self.data {
            NpyData::I32(values) => Some(values),
            _ => None,
        }
    }

    pub fn as_u16(&self) -> Option<&[u16]> {
        match &self.data {
            NpyData::U16(values) => Some(values),
            _ => None,
        }
    }
}

fn parse_header(header: &str) -> Result<(String, Vec<usize>), String> {
    let descr_start = header.find("'descr':").ok_or("npy header without descr")? + "'descr':".len();
    let descr_rest = header[descr_start..].trim_start();
    let quote = descr_rest
        .chars()
        .next()
        .ok_or("npy header with empty descr")?;
    if quote != '\'' && quote != '"' {
        return Err("npy descr is not a string".into());
    }
    let descr_end = descr_rest[1..]
        .find(quote)
        .ok_or("unterminated npy descr")?
        + 1;
    let descr = descr_rest[1..descr_end].to_string();

    if header
        .split_once("'fortran_order':")
        .map(|(_, rest)| rest.trim_start().starts_with("True"))
        .unwrap_or(false)
    {
        return Err("Fortran-order npy arrays are unsupported".into());
    }

    let shape_start = header.find("'shape':").ok_or("npy header without shape")? + "'shape':".len();
    let shape_text = &header[shape_start..];
    let open = shape_text.find('(').ok_or("npy shape is not a tuple")?;
    let close = shape_text.find(')').ok_or("unterminated npy shape")?;
    let shape = shape_text[open + 1..close]
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            part.parse::<usize>()
                .map_err(|e| format!("bad npy shape: {e}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((descr, shape))
}

fn decode_member(bytes: &[u8]) -> Result<NpyArray, String> {
    const MAGIC: &[u8] = b"\x93NUMPY";
    if !bytes.starts_with(MAGIC) {
        return Err("not an npy member".into());
    }
    let major = bytes[6];
    let (header_len, data_start) = if major == 1 {
        (u16::from_le_bytes([bytes[8], bytes[9]]) as usize, 10)
    } else {
        (
            u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize,
            12,
        )
    };
    let header = std::str::from_utf8(&bytes[data_start..data_start + header_len])
        .map_err(|e| format!("npy header is not utf-8: {e}"))?;
    let (descr, shape) = parse_header(header)?;
    let payload = &bytes[data_start + header_len..];
    let count: usize = shape.iter().product();

    let data = match descr.as_str() {
        "<f8" | "f8" => {
            let (items, _) = payload.as_chunks::<8>();
            NpyData::F64(
                items
                    .iter()
                    .take(count)
                    .map(|c| f64::from_le_bytes(*c))
                    .collect(),
            )
        }
        "<f4" | "f4" => {
            let (items, _) = payload.as_chunks::<4>();
            NpyData::F32(
                items
                    .iter()
                    .take(count)
                    .map(|c| f32::from_le_bytes(*c))
                    .collect(),
            )
        }
        "<i4" | "i4" => {
            let (items, _) = payload.as_chunks::<4>();
            NpyData::I32(
                items
                    .iter()
                    .take(count)
                    .map(|c| i32::from_le_bytes(*c))
                    .collect(),
            )
        }
        "<u2" | "u2" => {
            let (pairs, _) = payload.as_chunks::<2>();
            NpyData::U16(
                pairs
                    .iter()
                    .take(count)
                    .map(|c| u16::from_le_bytes(*c))
                    .collect(),
            )
        }
        "|u1" | "<u1" | "u1" => NpyData::U8(payload.iter().copied().take(count).collect()),
        other => return Err(format!("unsupported npy dtype {other}")),
    };
    Ok(NpyArray { shape, data })
}

/// Read only the named numeric members of an `.npz` archive, keyed without
/// `.npy`. Skipping unused members matters for the 153 MB road graph: its name
/// and component arrays are large but the geometry layer does not need them.
pub fn read_npz_selected(
    path: &Path,
    wanted: &HashSet<&str>,
) -> Result<HashMap<String, NpyArray>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("read {} as zip: {e}", path.display()))?;
    let mut out = HashMap::new();
    for index in 0..archive.len() {
        let mut member = archive
            .by_index(index)
            .map_err(|e| format!("zip member {index}: {e}"))?;
        let name = member
            .name()
            .map_err(|e| format!("zip member {index} name: {e}"))?
            .trim_end_matches(".npy")
            .to_string();
        if !wanted.contains(name.as_str()) {
            continue;
        }
        let mut bytes = Vec::new();
        member
            .read_to_end(&mut bytes)
            .map_err(|e| format!("read {name}: {e}"))?;
        match decode_member(&bytes) {
            Ok(array) => {
                out.insert(name, array);
            }
            // Object arrays (pickled ename_raw) are intentionally skipped.
            Err(err) if err.contains("unsupported npy dtype") => {
                tracing::debug!(member = %name, %err, "skipping npz member");
            }
            Err(err) => return Err(format!("{name}: {err}")),
        }
    }
    Ok(out)
}

/// Read every numeric member of an `.npz` archive.
pub fn read_npz(path: &Path) -> Result<HashMap<String, NpyArray>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let archive =
        zip::ZipArchive::new(file).map_err(|e| format!("read {} as zip: {e}", path.display()))?;
    let wanted: HashSet<String> = archive
        .file_names()
        .filter_map(|name| name.ok())
        .map(|name| name.trim_end_matches(".npy").to_string())
        .collect();
    let wanted_refs: HashSet<&str> = wanted.iter().map(String::as_str).collect();
    read_npz_selected(path, &wanted_refs)
}
