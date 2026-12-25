use crate::config::{Offsets, OFFSETS};
use crate::sys::{read_bytes, MachErr};
use mach2::mach_types::task_t;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default)]
pub struct Vec3 { pub x: f32, pub y: f32, pub z: f32 }

#[derive(Clone, Copy, Debug, Default)]
pub struct Player { pub pos: Vec3, pub health: f32, pub name: [u8; 32] }

#[derive(Clone, Copy, Debug, Default)]
pub struct ViewMatrix { pub m: [f32; 16] }

fn read_f32(task: task_t, addr: u64) -> Result<f32, MachErr> {
    let mut b = [0u8; 4]; read_bytes(task, addr, &mut b)?;
    Ok(f32::from_le_bytes(b))
}
fn read_u64(task: task_t, addr: u64) -> Result<u64, MachErr> {
    let mut b = [0u8; 8]; read_bytes(task, addr, &mut b)?;
    Ok(u64::from_le_bytes(b))
}
fn read_u32(task: task_t, addr: u64) -> Result<u32, MachErr> {
    let mut b = [0u8; 4]; read_bytes(task, addr, &mut b)?;
    Ok(u32::from_le_bytes(b))
}
fn read_vec3(task: task_t, addr: u64) -> Result<Vec3, MachErr> {
    Ok(Vec3 { x: read_f32(task, addr)?, y: read_f32(task, addr + 4)?, z: read_f32(task, addr + 8)? })
}
fn read_matrix(task: task_t, addr: u64) -> Result<ViewMatrix, MachErr> {
    let mut buf = [0u8; 64]; read_bytes(task, addr, &mut buf)?;
    let mut m = [0f32; 16];
    for i in 0..16 { m[i] = f32::from_le_bytes(buf[i * 4..(i + 1) * 4].try_into().unwrap()); }
    Ok(ViewMatrix { m })
}

pub fn world_to_screen(world: Vec3, cam: Vec3, vm: &ViewMatrix, screen: (f32, f32)) -> Option<(f32, f32)> {
    let dx = world.x - cam.x;
    let dy = world.y - cam.y;
    let dz = world.z - cam.z;
    let m = &vm.m;
    let clip_x = dx * m[0] + dy * m[4] + dz * m[8] + m[12];
    let clip_y = dx * m[1] + dy * m[5] + dz * m[9] + m[13];
    let clip_w = dx * m[3] + dy * m[7] + dz * m[11] + m[15];
    if clip_w < 0.01 { return None; }
    let inv = 1.0 / clip_w;
    let sx = (clip_x * inv + 1.0) * 0.5 * screen.0;
    let sy = (1.0 - clip_y * inv) * 0.5 * screen.1;
    if !sx.is_finite() || !sy.is_finite() { return None; }
    Some((sx, sy))
}

fn read_local_state(task: task_t, base: u64, off: &Offsets) -> Result<u64, MachErr> {
    let gs = read_u64(task, base + off.game_state)?;
    if gs == 0 { return Err(-1); }
    Ok(gs)
}

fn read_players(task: task_t, base: u64, off: &Offsets) -> Result<Vec<Player>, MachErr> {
    let gs = read_local_state(task, base, off)?;
    let list_ptr = read_u64(task, gs + off.player_list)?;
    let count = read_u32(task, gs + off.player_count)? as usize;
    if list_ptr == 0 || count == 0 || count > 1024 { return Ok(Vec::new()); }
    let mut out = Vec::with_capacity(count.min(64));
    for i in 0..count.min(64) {
        let entry = list_ptr + (i as u64) * off.player_stride;
        let pos = match read_vec3(task, entry + off.player_pos) { Ok(v) => v, Err(_) => continue };
        let health = read_f32(task, entry + off.player_health).unwrap_or(0.0);
        if health <= 0.0 { continue; }
        let mut name = [0u8; 32];
        if let Ok(np) = read_u64(task, entry + off.player_name) {
            if np != 0 { let _ = read_bytes(task, np, &mut name); }
        }
        out.push(Player { pos, health, name });
    }
    Ok(out)
}

pub fn run_esp(task: task_t, base: u64, screen: (f32, f32)) {
    let off = OFFSETS;
    if !off.is_filled() {
        eprintln!("[esp] offsets not filled — see config.rs DUMP notes");
        std::thread::sleep(Duration::from_millis(1000));
        return;
    }
    let gs = match read_local_state(task, base, &off) {
        Ok(g) => g, Err(_) => { eprintln!("[esp] game_state unreachable"); return; }
    };
    let vm = match read_matrix(task, gs + off.view_matrix) { Ok(v) => v, Err(_) => return };
    let cam = read_vec3(task, gs + off.camera_pos).unwrap_or_default();
    let players = read_players(task, base, &off).unwrap_or_default();

    print!("\x1b[2J\x1b[H");
    println!("[esp] {} players", players.len());
    for p in &players {
        let name = std::str::from_utf8(&p.name).unwrap_or("?").trim_end_matches('\0');
        if let Some((sx, sy)) = world_to_screen(p.pos, cam, &vm, screen) {
            println!("{:<16} hp={:>5.1}  x={:>7.1} y={:>7.1} z={:>7.1}  screen=({:>6.1},{:>6.1})",
                name, p.health, p.pos.x, p.pos.y, p.pos.z, sx, sy);
        }
    }
    std::thread::sleep(Duration::from_millis(33));
}
