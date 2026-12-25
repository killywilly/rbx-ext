//! Diagnostic probes — dump the target's regions and mach header so we can
//! see the real segment layout before guessing at struct offsets.

use crate::sys::{read_bytes, walk_regions};
use mach2::mach_types::task_t;

/// Print every readable region in the target, size and protection.
pub fn dump_regions(task: task_t, image_base: u64) {
    let regions = walk_regions(task, true);
    println!("[regions] {} total, image_base=0x{:x}", regions.len(), image_base);
    let window_start = image_base;
    let window_end = image_base + 512 * 1024 * 1024;
    for r in regions {
        let in_window = r.end > window_start && r.start < window_end;
        if !in_window {
            continue;
        }
        println!(
            "  0x{:016x} .. 0x{:016x}  size=0x{:x}  prot=0x{:x}",
            r.start,
            r.end,
            r.end - r.start,
            r.prot
        );
    }
}

/// Read the Mach-O header at `base` and print the load commands summary.
/// Returns the __DATA segment's vmaddr and vmsize if found.
#[derive(Clone, Copy, Debug)]
pub struct MachoInfo {
    pub text_vmaddr: u64,
    pub data_vmaddr: u64,
    pub data_vmsize: u64,
}

pub fn dump_macho(task: task_t, base: u64) -> Option<MachoInfo> {
    let mut hdr = [0u8; 32];
    if read_bytes(task, base, &mut hdr).is_err() {
        println!("[macho] cannot read header at 0x{:x}", base);
        return None;
    }
    let magic = u32::from_le_bytes(hdr[0..4].try_into().unwrap());
    let ncmds = u32::from_le_bytes(hdr[16..20].try_into().unwrap());
    let sizeofcmds = u32::from_le_bytes(hdr[20..24].try_into().unwrap());
    println!(
        "[macho] magic=0x{:x}  ncmds={}  sizeofcmds={}",
        magic, ncmds, sizeofcmds
    );

    let mut cmds = vec![0u8; sizeofcmds as usize];
    if read_bytes(task, base + 32, &mut cmds).is_err() {
        println!("[macho] cannot read load commands");
        return None;
    }

    let mut info = MachoInfo { text_vmaddr: 0, data_vmaddr: 0, data_vmsize: 0 };
    let mut cursor = 0usize;
    for _ in 0..ncmds {
        if cursor + 8 > cmds.len() {
            break;
        }
        let cmd = u32::from_le_bytes(cmds[cursor..cursor + 4].try_into().unwrap());
        let cmdsize = u32::from_le_bytes(cmds[cursor + 4..cursor + 8].try_into().unwrap()) as usize;
        if cmdsize == 0 {
            break;
        }
        // LC_SEGMENT_64 = 0x19
        if cmd == 0x19 && cursor + 72 <= cmds.len() {
            let segname = &cmds[cursor + 8..cursor + 24];
            let vmaddr = u64::from_le_bytes(
                cmds[cursor + 24..cursor + 32].try_into().unwrap(),
            );
            let vmsize = u64::from_le_bytes(
                cmds[cursor + 32..cursor + 40].try_into().unwrap(),
            );
            let name = String::from_utf8_lossy(segname)
                .trim_end_matches('\0')
                .to_string();
            println!(
                "  seg {}  vmaddr=0x{:x}  vmsize=0x{:x}",
                name, vmaddr, vmsize
            );
            if name == "__TEXT" {
                info.text_vmaddr = vmaddr;
            } else if name == "__DATA" {
                info.data_vmaddr = vmaddr;
                info.data_vmsize = vmsize;
            }
        }
        cursor += cmdsize;
    }
    if info.text_vmaddr == 0 || info.data_vmaddr == 0 {
        return None;
    }
    Some(info)
}
