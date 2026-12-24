// SPDX-License-Identifier: GPL-2.0-or-later

use std::ffi::c_void;
use std::fs::{self, File, OpenOptions};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::ptr::null_mut;

use super::super::common::Io;
use super::{CDB, Disk};

const SENSE: usize = 32;
const TO_DEVICE: i32 = -2;
const TIMEOUT_MS: u32 = 20_000;

/// `struct sg_io_hdr` of scsi/sg.h.
#[repr(C)]
struct Command {
    interface_id: i32,
    direction: i32,
    cmd_len: u8,
    sense_len: u8,
    iovec_count: u16,
    data_len: u32,
    data: *mut c_void,
    cmd: *const u8,
    sense: *mut u8,
    timeout: u32,
    flags: u32,
    pack_id: i32,
    user: *mut c_void,
    status: u8,
    masked_status: u8,
    msg_status: u8,
    sense_written: u8,
    host_status: u16,
    driver_status: u16,
    residual: i32,
    duration: u32,
    info: u32,
}

nix::ioctl_readwrite_bad!(sg_io, 0x2285, Command);

pub fn enumerate() -> Vec<Disk> {
    let read = |dir: &Path, name: &str| {
        let text = fs::read_to_string(dir.join("device").join(name)).ok()?;
        Some(text.trim().to_string())
    };
    fs::read_dir("/sys/block")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|block| {
            let dir = block.path();
            let name = block.file_name().into_string().ok()?;
            Some(Disk {
                path: format!("/dev/{name}"),
                vendor: read(&dir, "vendor")?,
                product: read(&dir, "model")?,
                id: read(&dir, "wwid")?,
            })
        })
        .collect()
}

/// An open disk that takes pass-through commands.
pub struct Scsi(File);

impl Scsi {
    pub fn open(path: &str) -> Result<Scsi, String> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map(Scsi)
            .map_err(|e| format!("disk would not open: {e}"))
    }
}

impl Io for Scsi {
    /// `data` is the 12-byte CDB followed by the data sent out.
    fn write(&mut self, data: &[u8]) -> Result<usize, String> {
        let (cdb, payload) = data.split_at(CDB.min(data.len()));
        let mut payload = payload.to_vec();
        let mut sense = [0u8; SENSE];
        let mut cmd = Command {
            interface_id: i32::from(b'S'),
            direction: TO_DEVICE,
            cmd_len: cdb.len() as u8,
            sense_len: SENSE as u8,
            iovec_count: 0,
            data_len: payload.len() as u32,
            data: payload.as_mut_ptr().cast(),
            cmd: cdb.as_ptr(),
            sense: sense.as_mut_ptr(),
            timeout: TIMEOUT_MS,
            flags: 0,
            pack_id: 0,
            user: null_mut(),
            status: 0,
            masked_status: 0,
            msg_status: 0,
            sense_written: 0,
            host_status: 0,
            driver_status: 0,
            residual: 0,
            duration: 0,
            info: 0,
        };
        // SAFETY: every buffer `cmd` points at outlives the synchronous call.
        unsafe { sg_io(self.0.as_raw_fd(), &mut cmd) }
            .map_err(|e| format!("SCSI pass-through failed: {}", std::io::Error::from(e)))?;
        if cmd.host_status != 0 {
            return Err(format!("SCSI pass-through failed: {:#x}", cmd.host_status));
        }
        Ok(data.len())
    }
    fn read(&mut self, _buf: &mut [u8], _timeout_ms: i32) -> Result<usize, String> {
        Ok(0)
    }
}
