mod config;
mod esp;
mod images;
mod scanner;
mod shape;
mod probe;
mod dump;
mod heapscan;
mod connect;
mod sys;

use std::env;
use std::process::exit;
use std::time::Duration;

fn main() {
    let args: Vec<String> = env::args().collect();
    let pid: i32 = if args.len() > 1 {
        args[1].parse().unwrap_or_else(|_| { eprintln!("usage: rbx-ext <pid>"); exit(1); })
    } else {
        eprintln!("usage: rbx-ext <pid>");
        eprintln!("find pid: `pgrep -f RobloxPlayer`");
        exit(1);
    };

    let task = match sys::get_task(pid) {
        Ok(t) => t,
        Err(kr) => {
            eprintln!("task_for_pid failed: kr={kr}");
            eprintln!("  → run as root:  sudo ./target/release/rbx-ext {pid}");
            eprintln!("  → or SIP-off + signed debugger entitlement");
            exit(2);
        }
    };

    let base = match images::image_base(task, config::OFFSETS.image_name) {
        Ok(b) => b,
        Err(kr) => {
            eprintln!("image_base failed: kr={kr}");
            eprintln!("  → confirm the process is RobloxPlayer and arm64");
            sys::deallocate_task(task);
            exit(3);
        }
    };

    println!("[init] task=0x{task:x}  base=0x{base:x}");

    if args.get(2).map(String::as_str) == Some("scan-shape") {
        let m = match probe::dump_macho(task, base) {
            Some(m) => m,
            None => { eprintln!("[scan-shape] macho parse failed"); sys::deallocate_task(task); return; }
        };
        let slide = base.wrapping_sub(m.text_vmaddr);
        let data_start = m.data_vmaddr.wrapping_add(slide);
        let data_end = data_start + m.data_vmsize;
        println!("[scan-shape] __DATA 0x{:x}..0x{:x} (slide 0x{:x})", data_start, data_end, slide);
        let hits = shape::scan_shape_in(task, data_start, m.data_vmsize, 32);
        for h in &hits {
            println!("shape @ 0x{:x}  list=0x{:x}  count={}",
                h.addr, h.player_list_ptr, h.player_count);
        }
        println!("[scan-shape] {} hits", hits.len());
        sys::deallocate_task(task);
        return;
    }

    // Default mode: attach and show the pipeline is live.
    if args.get(2).is_none() {
        let t = connect::Target { pid, task, image_base: base, image_name: config::OFFSETS.image_name.to_string() };
        println!("[connect] pid={} task=0x{:x} base=0x{:x} module={}",
            t.pid, t.task, t.image_base, t.image_name);
        // Read 16 bytes from the module's own __TEXT header — sanity check.
        let mut hdr = [0u8; 16];
        match t.read(t.image_base, &mut hdr) {
            Ok(_) => {
                println!("[connect] first 16 bytes at base: {}", hdr.iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));
                println!("[connect] magic: 0x{:08x} (0xfeedfacf = arm64 macho)", u32::from_le_bytes(hdr[0..4].try_into().unwrap()));
            }
            Err(kr) => println!("[connect] read at base failed: kr={}", kr),
        }
        println!("[connect] ready. commands: read <hexaddr> <size>, write <hexaddr> <hexbytes>, follow <hexoff,hexoff,...>, dump <hexaddr> <size>");
        // Keep the task port live for interactive commands.
        std::mem::forget(t);
        return;
    }

    if args.get(2).map(String::as_str) == Some("read") {
        let addr_hex = args.get(3).map(String::as_str).unwrap_or("0");
        let size: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(64);
        let addr = u64::from_str_radix(addr_hex.trim_start_matches("0x"), 16).unwrap_or(0);
        if addr == 0 { eprintln!("usage: rbx-ext <pid> read <hexaddr> [size]"); sys::deallocate_task(task); return; }
        let mut buf = vec![0u8; size.min(4096)];
        match sys::read_bytes(task, addr, &mut buf) {
            Ok(_) => {
                println!("[read] 0x{:x} ({} bytes):", addr, buf.len());
                for (i, b) in buf.iter().enumerate() {
                    if i % 16 == 0 { print!("  "); }
                    print!("{:02x} ", b);
                    if (i + 1) % 16 == 0 { println!(); }
                }
                if buf.len() % 16 != 0 { println!(); }
            }
            Err(kr) => eprintln!("[read] failed: kr={}", kr),
        }
        sys::deallocate_task(task);
        return;
    }

    if args.get(2).map(String::as_str) == Some("follow") {
        let path_str = args.get(3).map(String::as_str).unwrap_or("");
        if path_str.is_empty() { eprintln!("usage: rbx-ext <pid> follow <off1,off2,...>"); sys::deallocate_task(task); return; }
        let path: Vec<u64> = path_str
            .split(',')
            .filter_map(|s| u64::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok())
            .collect();
        let t = connect::Target { pid, task, image_base: base, image_name: config::OFFSETS.image_name.to_string() };
        match t.follow(&path) {
            Ok(hops) => {
                println!("[follow] {} hops:", hops.len());
                for (i, h) in hops.iter().enumerate() {
                    println!("  hop {}: 0x{:x}", i, h);
                }
            }
            Err(e) => eprintln!("[follow] {}", e),
        }
        std::mem::forget(t);
        return;
    }

    if args.get(2).map(String::as_str) == Some("scan-heap") {
        let m = match probe::dump_macho(task, base) {
            Some(m) => m,
            None => { eprintln!("[scan-heap] macho parse failed"); sys::deallocate_task(task); return; }
        };
        let slide = base.wrapping_sub(m.text_vmaddr);
        let data_start = m.data_vmaddr.wrapping_add(slide);
        let hits = heapscan::scan_heap_ptrs(task, data_start, m.data_vmsize, 32);
        for h in &hits {
            println!("slot @ 0x{:x}  struct=0x{:x}  list=0x{:x}  count={}",
                h.slot_addr, h.struct_addr, h.list_ptr, h.count);
        }
        println!("[scan-heap] {} hits", hits.len());
        sys::deallocate_task(task);
        return;
    }
    if args.get(2).map(String::as_str) == Some("dump") {
        let addr_hex = args.get(3).map(String::as_str).unwrap_or("0");
        let size: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(128);
        let addr = u64::from_str_radix(addr_hex.trim_start_matches("0x"), 16).unwrap_or(0);
        if addr == 0 { eprintln!("usage: rbx-ext <pid> dump <hexaddr> [size]"); sys::deallocate_task(task); return; }
        dump::dump_at(task, addr, size);
        sys::deallocate_task(task);
        return;
    }
    if args.get(2).map(String::as_str) == Some("regions") {
        probe::dump_regions(task, base);
        sys::deallocate_task(task);
        return;
    }
    if args.get(2).map(String::as_str) == Some("macho") {
        probe::dump_macho(task, base);
        sys::deallocate_task(task);
        return;
    }

    if args.get(2).map(String::as_str) == Some("scan") {
        let hex = args.get(3).cloned().unwrap_or_default();
        let pattern: Vec<u8> = (0..hex.len()).step_by(2)
            .filter_map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
            .collect();
        if pattern.is_empty() {
            eprintln!("usage: rbx-ext <pid> scan <hexbytes>");
            sys::deallocate_task(task);
            exit(4);
        }
        let hits = scanner::scan_image(task, config::OFFSETS.image_name, &pattern, 16).unwrap_or_default();
        for h in &hits { println!("hit @ 0x{:x}  region 0x{:x}", h.addr, h.region_start); }
        println!("[scan] {} hits", hits.len());
        sys::deallocate_task(task);
        return;
    }

    // If offsets aren't filled, print once and exit. No point spinning.
    if !config::OFFSETS.is_filled() {
        eprintln!("[esp] offsets not filled — see config.rs DUMP notes");
        eprintln!("[esp] fill config.rs from an lldb dump, then rerun");
        sys::deallocate_task(task);
        return;
    }
    loop {
        esp::run_esp(task, base, (1920.0, 1080.0));
        std::thread::sleep(Duration::from_millis(33));
    }
}
