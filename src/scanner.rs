use crate::images::image_base;
use crate::sys::{read_bytes, walk_regions, MachErr};
use mach2::mach_types::task_t;

pub const PTR_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;

#[derive(Clone, Copy, Debug)]
pub struct ScanHit {
    pub addr: u64,
    pub region_start: u64,
}

pub fn scan_pattern(task: task_t, base: u64, range: u64, pattern: &[u8], max_hits: usize) -> Vec<ScanHit> {
    let mut hits = Vec::new();
    if pattern.is_empty() { return hits; }
    let regions = walk_regions(task, false);
    for reg in regions {
        if reg.end <= base || reg.start >= base + range { continue; }
        let start = reg.start.max(base);
        let end = reg.end.min(base + range);
        let mut cursor = start;
        const CHUNK: usize = 1 << 20;
        let mut carry: Vec<u8> = Vec::new();
        while cursor < end {
            let take = ((end - cursor) as usize).min(CHUNK);
            let mut buf = vec![0u8; take];
            if read_bytes(task, cursor, &mut buf).is_err() {
                cursor += take as u64;
                carry.clear();
                continue;
            }
            let mut window = carry.clone();
            window.extend_from_slice(&buf);
            let base_addr = cursor - carry.len() as u64;
            let needle = pattern.len();
            let mut i = 0usize;
            while i + needle <= window.len() {
                if &window[i..i + needle] == pattern {
                    hits.push(ScanHit { addr: base_addr + i as u64, region_start: reg.start });
                    if hits.len() >= max_hits { return hits; }
                }
                i += 1;
            }
            let keep = needle.saturating_sub(1);
            carry = window[window.len().saturating_sub(keep)..].to_vec();
            cursor += take as u64;
        }
    }
    hits
}

pub fn scan_image(task: task_t, name: &str, pattern: &[u8], max_hits: usize) -> Result<Vec<ScanHit>, MachErr> {
    let base = image_base(task, name)?;
    const RANGE: u64 = 512 * 1024 * 1024;
    Ok(scan_pattern(task, base, RANGE, pattern, max_hits))
}
