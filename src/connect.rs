//! The connector — the working core, no offsets required.
//! Attach once, then read/write/scan arbitrary addresses in the target.

use crate::images::image_base;
use crate::sys::{deallocate_task, get_task, read_bytes, write_bytes};
use mach2::mach_types::task_t;

pub struct Target {
    pub pid: i32,
    pub task: task_t,
    pub image_base: u64,
    pub image_name: String,
}

pub fn attach(pid: i32, image_name: &str) -> Result<Target, String> {
    let task = get_task(pid).map_err(|kr| {
        format!(
            "task_for_pid failed: kr={} — run as root or SIP-off",
            kr
        )
    })?;
    let base = image_base(task, image_name).map_err(|kr| {
        deallocate_task(task);
        format!("image_base failed: kr={} — not a {} process?", kr, image_name)
    })?;
    Ok(Target {
        pid,
        task,
        image_base: base,
        image_name: image_name.to_string(),
    })
}

impl Target {
    pub fn read(&self, addr: u64, buf: &mut [u8]) -> Result<(), i32> {
        read_bytes(self.task, addr, buf)
    }

    pub fn read_u64(&self, addr: u64) -> Result<u64, i32> {
        let mut b = [0u8; 8];
        self.read(addr, &mut b)?;
        Ok(u64::from_le_bytes(b))
    }

    pub fn read_u32(&self, addr: u64) -> Result<u32, i32> {
        let mut b = [0u8; 4];
        self.read(addr, &mut b)?;
        Ok(u32::from_le_bytes(b))
    }

    pub fn read_f32(&self, addr: u64) -> Result<f32, i32> {
        let mut b = [0u8; 4];
        self.read(addr, &mut b)?;
        Ok(f32::from_le_bytes(b))
    }

    pub fn write(&self, addr: u64, bytes: &[u8]) -> Result<(), i32> {
        write_bytes(self.task, addr, bytes)
    }

    /// Follow a chain of pointer offsets, starting from the image base.
    /// `path` is a list of offsets to add before each dereference, e.g.
    /// `[0x1a2b3c4, 0x40, 0x18]` means:
    ///   base + 0x1a2b3c4 → deref → +0x40 → deref → +0x18 → final.
    /// Returns the final address (not dereferenced) and all intermediate
    /// hops, which is what you want for building an ESP on top.
    pub fn follow(&self, path: &[u64]) -> Result<Vec<u64>, String> {
        let mut hops = Vec::with_capacity(path.len() + 1);
        let mut cur = self.image_base;
        hops.push(cur);
        for (i, off) in path.iter().enumerate() {
            let slot = cur.wrapping_add(*off);
            let next = self.read_u64(slot).map_err(|kr| {
                format!("hop {} read failed: kr={} at 0x{:x}", i, kr, slot)
            })?;
            hops.push(next);
            cur = next;
        }
        Ok(hops)
    }

    pub fn dump(&self, addr: u64, size: usize) {
        let mut buf = vec![0u8; size.min(4096)];
        if self.read(addr, &mut buf).is_err() {
            println!("[dump] read failed at 0x{:x}", addr);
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
}

impl Drop for Target {
    fn drop(&mut self) {
        deallocate_task(self.task);
    }
}
