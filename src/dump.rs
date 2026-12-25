use crate::sys::read_bytes;
use mach2::mach_types::task_t;

pub fn dump_at(task: task_t, addr: u64, size: usize) {
    if size == 0 || size > 4096 { eprintln!("dump size 1..4096"); return; }
    let mut buf = vec![0u8; size];
    if read_bytes(task, addr, &mut buf).is_err() {
        eprintln!("[dump] read failed at 0x{:x}", addr);
        return;
    }
    for row in 0..(buf.len() + 15) / 16 {
        let off = row * 16;
        let chunk = &buf[off..buf.len().min(off + 16)];
        print!("0x{:016x}  ", addr + off as u64);
        for i in 0..16 {
            if i < chunk.len() { print!("{:02x} ", chunk[i]); } else { print!("   "); }
            if i == 7 { print!(" "); }
        }
        print!(" |");
        for b in chunk {
            let c = *b as char;
            print!("{}", if c.is_ascii_graphic() || c == ' ' { c } else { '.' });
        }
        println!("|");
    }
}
