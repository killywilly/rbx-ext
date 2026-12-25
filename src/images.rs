use crate::sys::{read_bytes, read_ty, MachErr};
use mach2::kern_return::KERN_SUCCESS;
use mach2::message::mach_msg_type_number_t;
use mach2::mach_types::task_t;
use mach2::task_info::{task_info_t, TASK_DYLD_INFO};
use std::ffi::CStr;

// mach_task_dyld_info_data_t is three natural_t-sized fields; count is 4.
// Not exported by mach2 0.4.3 — define here.
const TASK_DYLD_INFO_COUNT: mach_msg_type_number_t = 4;

#[repr(C)]
struct TaskDyldInfo {
    all_image_info_addr: u64,
    all_image_info_size: u64,
    all_image_info_format: i32,
}

const OFF_VERSION: u64 = 0x00;
const OFF_INFO_ARRAY: u64 = 0x08;
const OFF_INFO_ARRAY_COUNT: u64 = 0x10;

#[repr(C)]
struct DyldImageInfo {
    image_load_address: u64,
    image_file_path: u64,
}

fn dyld_info(task: task_t) -> Result<TaskDyldInfo, MachErr> {
    let mut info = TaskDyldInfo {
        all_image_info_addr: 0,
        all_image_info_size: 0,
        all_image_info_format: 0,
    };
    let mut count: mach_msg_type_number_t = TASK_DYLD_INFO_COUNT;
    // task_info is a libc syscall, not exported by mach2 0.4.3.
    let kr = unsafe {
        libc::task_info(
            task as libc::c_uint,
            TASK_DYLD_INFO as libc::c_uint,
            &mut info as *mut _ as task_info_t,
            &mut count,
        )
    };
    if kr != KERN_SUCCESS {
        return Err(kr);
    }
    Ok(info)
}

pub fn image_base(task: task_t, name: &str) -> Result<u64, MachErr> {
    let dyld = dyld_info(task)?;
    if dyld.all_image_info_addr == 0 {
        return Err(-1);
    }
    let _v: u32 = read_ty(task, dyld.all_image_info_addr + OFF_VERSION)?;
    let array_ptr: u64 = read_ty(task, dyld.all_image_info_addr + OFF_INFO_ARRAY)?;
    let array_count: u32 = read_ty(task, dyld.all_image_info_addr + OFF_INFO_ARRAY_COUNT)?;

    const MAX_IMAGES: u32 = 4096;
    let count = array_count.min(MAX_IMAGES);
    if count == 0 {
        return Err(-1);
    }

    let mut buf = vec![0u8; (count as usize) * std::mem::size_of::<DyldImageInfo>()];
    read_bytes(task, array_ptr, &mut buf)?;

    for i in 0..count as usize {
        let off = i * std::mem::size_of::<DyldImageInfo>();
        let entry: DyldImageInfo = unsafe {
            std::ptr::read_unaligned(buf[off..].as_ptr() as *const DyldImageInfo)
        };
        if entry.image_file_path == 0 {
            continue;
        }
        let mut path_buf = [0u8; 512];
        if read_bytes(task, entry.image_file_path, &mut path_buf).is_err() {
            continue;
        }
        let cstr = unsafe { CStr::from_ptr(path_buf.as_ptr() as *const i8) };
        if let Ok(path) = cstr.to_str() {
            if path.ends_with(name) {
                return Ok(entry.image_load_address);
            }
        }
    }
    Err(-1)
}
