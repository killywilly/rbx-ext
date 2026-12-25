use mach2::kern_return::KERN_SUCCESS;
use mach2::mach_types::task_t;
use mach2::message::mach_msg_type_number_t;
use mach2::traps::{mach_task_self, task_for_pid};
use mach2::vm::{mach_vm_protect, mach_vm_read_overwrite, mach_vm_region_recurse, mach_vm_write};
use mach2::vm_region::{vm_region_basic_info_data_64_t, vm_region_recurse_info_t};
use mach2::vm_types::{mach_vm_address_t, mach_vm_size_t};
#[allow(unused_imports)]
use std::mem::size_of;

pub type MachErr = i32;

pub fn read_bytes(task: task_t, addr: u64, buf: &mut [u8]) -> Result<(), MachErr> {
    if buf.is_empty() { return Ok(()); }
    let mut out_size: mach_vm_size_t = 0;
    let kr = unsafe {
        mach_vm_read_overwrite(
            task, addr as mach_vm_address_t, buf.len() as mach_vm_size_t,
            buf.as_mut_ptr() as mach_vm_address_t, &mut out_size,
        )
    };
    if kr != KERN_SUCCESS { return Err(kr); }
    if out_size as usize != buf.len() { return Err(-1); }
    Ok(())
}

pub fn read_ty<T: Copy>(task: task_t, addr: u64) -> Result<T, MachErr> {
    let mut buf = vec![0u8; size_of::<T>()];
    read_bytes(task, addr, &mut buf)?;
    Ok(unsafe { std::ptr::read_unaligned(buf.as_ptr() as *const T) })
}

pub fn write_bytes(task: task_t, addr: u64, bytes: &[u8]) -> Result<(), MachErr> {
    if bytes.is_empty() { return Ok(()); }
    let kr = unsafe {
        mach_vm_write(
            task,
            addr as mach_vm_address_t,
            bytes.as_ptr() as usize,
            bytes.len() as mach_msg_type_number_t,
        )
    };
    if kr != KERN_SUCCESS { return Err(kr); }
    Ok(())
}

pub fn get_task(pid: i32) -> Result<task_t, MachErr> {
    let mut task: task_t = 0;
    let kr = unsafe { task_for_pid(mach_task_self(), pid, &mut task) };
    if kr != KERN_SUCCESS { return Err(kr); }
    Ok(task)
}

pub fn deallocate_task(_task: task_t) {}

#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub start: u64, pub end: u64,
    pub prot: i32, pub max_prot: i32, pub init_prot: i32,
}

pub fn walk_regions(task: task_t, include_unreadable: bool) -> Vec<Region> {
    let mut out = Vec::new();
    let mut addr: u64 = 1;
    let mut first_err: Option<i32> = None;
    loop {
        let mut size: mach_vm_size_t = 0;
        let mut depth: u32 = 0;
        let mut info: vm_region_basic_info_data_64_t = unsafe { std::mem::zeroed() };
        let mut count: u32 = 9; // VM_REGION_BASIC_INFO_COUNT_64
        let kr = unsafe {
            mach_vm_region_recurse(task, &mut addr as *mut u64 as *mut mach_vm_address_t,
                &mut size, &mut depth,
                &mut info as *mut _ as vm_region_recurse_info_t, &mut count)
        };
        if kr != KERN_SUCCESS {
            if first_err.is_none() { first_err = Some(kr); }
            break;
        }
        if include_unreadable || info.protection != 0 {
            out.push(Region { start: addr, end: addr + size,
                prot: info.protection, max_prot: info.max_protection, init_prot: info.protection });
        }
        let next = addr.saturating_add(size);
        if next <= addr { break; }
        addr = next;
    }
    if out.is_empty() {
        if let Some(kr) = first_err {
            eprintln!("[walk_regions] failed early: kr={kr}");
        }
    }
    out
}

pub fn mprotect_region(task: task_t, addr: u64, size: u64, prot: i32) -> Result<(), MachErr> {
    let kr = unsafe {
        mach_vm_protect(task, addr as mach_vm_address_t, size as mach_vm_size_t, 0, prot)
    };
    if kr != KERN_SUCCESS { return Err(kr); }
    Ok(())
}
