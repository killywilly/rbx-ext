//! Shape scanner — finds the game-state struct by its layout, not by
//! string literals. Works when Roblox strips/encrypts symbols and strings.
//!
//! Assumed layout (from public reversed docs of the arm64 client, matches
//! the offsets block in config.rs):
//!   +0x00  u64  player_list_ptr   (heap address, nonzero)
//!   +0x08  u32  player_count      (1..=64)
//!   +0x0C  u32  pad
//!   +0x10  f32  view_matrix[16]   (row-major, diagonal nonzero, off-diag small)
//!
//! Candidates are filtered by all four conditions before a hit is reported.

use crate::images::image_base;
use crate::sys::{read_bytes, walk_regions, MachErr};
use mach2::mach_types::task_t;

#[derive(Clone, Copy, Debug)]
pub struct ShapeHit {
    pub addr: u64,
    pub player_list_ptr: u64,
    pub player_count: u32,
}

/// Walk the `__DATA`-ish regions of the target. `image` is the base address
/// resolved by `image_base`. `window` bounds the scan to a distance from the
/// base — 128 MiB is enough for the arm64 client's data segment.
pub fn scan_shape(task: task_t, image: u64, window: u64, max_hits: usize) -> Vec<ShapeHit> {
    let mut hits = Vec::new();
    let regions = walk_regions(task, false);
    const STRIDE: u64 = 8; // qword-aligned candidates
    for reg in regions {
        // Only scan regions that overlap the data segment window.
        if reg.end <= image || reg.start >= image + window { continue; }
        let start = (reg.start.max(image) + (STRIDE - 1)) & !(STRIDE - 1);
        let end = reg.end.min(image + window);
        let mut cursor = start;
        const CHUNK: usize = 1 << 20; // 1 MiB read window
        while cursor < end {
            let take = ((end - cursor) as usize).min(CHUNK);
            let mut buf = vec![0u8; take];
            if read_bytes(task, cursor, &mut buf).is_err() {
                cursor += take as u64;
                continue;
            }
            // Try every qword-aligned offset inside the chunk.
            let mut i = 0usize;
            while i + 88 <= buf.len() {
                let pl_ptr = u64::from_le_bytes(buf[i..i + 8].try_into().unwrap());
                let pl_cnt = u32::from_le_bytes(buf[i + 8..i + 12].try_into().unwrap());
                if pl_ptr == 0 || pl_ptr < 0x1000_0000 { i += STRIDE as usize; continue; }
                if pl_cnt == 0 || pl_cnt > 64 { i += STRIDE as usize; continue; }
                // The view matrix begins at +0x10 (16 f32 = 64 bytes).
                // Check that the diagonal elements are plausible floats.
                let mut ok = true;
                for k in 0..4usize {
                    let f = f32::from_le_bytes(
                        buf[i + 0x10 + k * 16..i + 0x10 + k * 16 + 4]
                            .try_into()
                            .unwrap(),
                    );
                    // Diagonals are the scale/rotation terms. Reject NaN, zero,
                    // or absurdly large values.
                    if !f.is_finite() || f == 0.0 || f.abs() > 1e4 { ok = false; break; }
                }
                if !ok { i += STRIDE as usize; continue; }
                // Confirm the pointer dereferences to something readable.
                let mut probe = [0u8; 8];
                if read_bytes(task, pl_ptr, &mut probe).is_err() {
                    i += STRIDE as usize;
                    continue;
                }
                hits.push(ShapeHit {
                    addr: cursor + i as u64,
                    player_list_ptr: pl_ptr,
                    player_count: pl_cnt,
                });
                if hits.len() >= max_hits { return hits; }
                i += STRIDE as usize;
            }
            cursor += take as u64;
        }
    }
    hits
}

/// Top-level convenience: resolve the image base, run the shape scan.
pub fn scan_image_shape(task: task_t, image_name: &str, max_hits: usize) -> Result<Vec<ShapeHit>, MachErr> {
    let base = image_base(task, image_name)?;
    const WINDOW: u64 = 128 * 1024 * 1024;
    Ok(scan_shape(task, base, WINDOW, max_hits))
}

/// Scan an explicit address range — bypasses the region walk entirely.
/// Pass `__DATA` runtime start and size (computed from the macho header).
pub fn scan_shape_in(task: task_t, start: u64, size: u64, max_hits: usize) -> Vec<ShapeHit> {
    use crate::sys::read_bytes;
    let mut hits = Vec::new();
    let end = start.saturating_add(size);
    const STRIDE: u64 = 8;
    let mut cursor = (start + (STRIDE - 1)) & !(STRIDE - 1);
    const CHUNK: usize = 1 << 20;
    while cursor < end {
        let take = ((end - cursor) as usize).min(CHUNK);
        let mut buf = vec![0u8; take];
        if read_bytes(task, cursor, &mut buf).is_err() {
            cursor += take as u64;
            continue;
        }
        let mut i = 0usize;
        while i + 88 <= buf.len() {
            let pl_ptr = u64::from_le_bytes(buf[i..i + 8].try_into().unwrap());
            let pl_cnt = u32::from_le_bytes(buf[i + 8..i + 12].try_into().unwrap());
            if pl_ptr == 0 || pl_ptr < 0x1000_0000 { i += STRIDE as usize; continue; }
            if pl_cnt == 0 || pl_cnt > 64 { i += STRIDE as usize; continue; }
            let mut ok = true;
            for k in 0..4usize {
                let f = f32::from_le_bytes(
                    buf[i + 0x10 + k * 16..i + 0x10 + k * 16 + 4].try_into().unwrap(),
                );
                if !f.is_finite() || f == 0.0 || f.abs() > 1e4 { ok = false; break; }
            }
            if !ok { i += STRIDE as usize; continue; }
            let mut probe = [0u8; 8];
            if read_bytes(task, pl_ptr, &mut probe).is_err() { i += STRIDE as usize; continue; }
            hits.push(ShapeHit { addr: cursor + i as u64, player_list_ptr: pl_ptr, player_count: pl_cnt });
            if hits.len() >= max_hits { return hits; }
            i += STRIDE as usize;
        }
        cursor += take as u64;
    }
    hits
}
