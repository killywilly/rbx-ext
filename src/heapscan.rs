//! Scan __DATA for heap pointers, dereference each, run the shape filter.
//! On arm64e Roblox, the game-state struct lives on the heap — the module
//! only holds a pointer to it.

use crate::sys::read_bytes;
use mach2::mach_types::task_t;

#[derive(Clone, Copy, Debug)]
pub struct HeapHit {
    pub slot_addr: u64,      // where in __DATA the pointer lives
    pub struct_addr: u64,    // the heap address it points to
    pub list_ptr: u64,
    pub count: u32,
}

/// Walk every 8-byte-aligned slot in `[start, start+size)`. For each qword
/// that looks like a heap pointer (`0x6000_0000_0000..0x8000_0000_0000`),
/// dereference and apply the shape filter on the pointee.
pub fn scan_heap_ptrs(task: task_t, start: u64, size: u64, max_hits: usize) -> Vec<HeapHit> {
    let mut hits = Vec::new();
    let end = start.saturating_add(size);
    let mut cursor = (start + 7) & !7;
    const CHUNK: usize = 1 << 20;
    const HEAP_MIN: u64 = 0x6000_0000_0000;
    const HEAP_MAX: u64 = 0x8000_0000_0000;
    while cursor < end {
        let take = ((end - cursor) as usize).min(CHUNK);
        let mut buf = vec![0u8; take];
        if read_bytes(task, cursor, &mut buf).is_err() { cursor += take as u64; continue; }
        let mut i = 0usize;
        while i + 8 <= buf.len() {
            let val = u64::from_le_bytes(buf[i..i + 8].try_into().unwrap());
            if val < HEAP_MIN || val > HEAP_MAX { i += 8; continue; }
            // Dereference the heap slot — read the candidate struct
            let mut sh = [0u8; 88];
            if read_bytes(task, val, &mut sh).is_err() { i += 8; continue; }
            let pl_ptr = u64::from_le_bytes(sh[0..8].try_into().unwrap());
            let pl_cnt = u32::from_le_bytes(sh[8..12].try_into().unwrap());
            if pl_ptr == 0 || pl_ptr < HEAP_MIN || pl_ptr > HEAP_MAX { i += 8; continue; }
            if pl_cnt == 0 || pl_cnt > 64 { i += 8; continue; }
            // Diagonal matrix check at +0x10
            let mut ok = true;
            for k in 0..4usize {
                let f = f32::from_le_bytes(sh[0x10 + k*16 .. 0x10 + k*16 + 4].try_into().unwrap());
                if !f.is_finite() || f == 0.0 || f.abs() > 1e4 { ok = false; break; }
            }
            if !ok { i += 8; continue; }
            hits.push(HeapHit { slot_addr: cursor + i as u64, struct_addr: val, list_ptr: pl_ptr, count: pl_cnt });
            if hits.len() >= max_hits { return hits; }
            i += 8;
        }
        cursor += take as u64;
    }
    hits
}
