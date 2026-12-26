use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::ptr::null_mut;
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetSecurityInfo, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    EqualSid, GetLengthSid, GetTokenInformation, OWNER_SECURITY_INFORMATION, TOKEN_QUERY,
    TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenMutexW, OpenProcessToken};

use super::Failure::{self, Gone, Other};

const BUSY: &str = "FoxDen is busy. Try again in a moment.";
const STRANGER: &str = "The FoxDen pipe belongs to another account, so it was not used.";
const ERROR_PIPE_BUSY: i32 = 231;
/// Lets the server see who is calling without being able to act as the caller.
const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
const SYNCHRONIZE: u32 = 0x0010_0000;

pub type Stream = File;

pub fn pipe_name() -> Result<String, String> {
    user_sid().map(|(_, sid)| format!(r"\\.\pipe\foxden-app-{sid}"))
}

pub fn open(name: &str) -> Result<File, Failure> {
    for _ in 0..50 {
        let opened = OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(name);
        match opened {
            Ok(file) => {
                return if owned_by_me(&file) { Ok(file) } else { Err(Other(STRANGER.into())) };
            }
            Err(e) if e.kind() == ErrorKind::NotFound => return Err(Gone),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) => thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(Other(format!("Cannot reach FoxDen: {e}"))),
        }
    }
    Err(Other(BUSY.into()))
}

/// Whether FoxDen holds its single-instance mutex in this session.
pub fn app_running() -> bool {
    let name: Vec<u16> = "Local\\FoxDenNative\0".encode_utf16().collect();
    let handle = unsafe { OpenMutexW(SYNCHRONIZE, 0, name.as_ptr()) };
    if handle.is_null() {
        return false;
    }
    unsafe { CloseHandle(handle) };
    true
}

/// This process's user as a raw SID and as text.
fn user_sid() -> Result<(Vec<u8>, String), String> {
    let failed = || format!("Cannot read this account's id: {}", std::io::Error::last_os_error());
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(failed());
        }
        let mut len = 0;
        GetTokenInformation(token, TokenUser, null_mut(), 0, &mut len);
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len);
        CloseHandle(token);
        if ok == 0 {
            return Err(failed());
        }
        let sid = (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let raw = std::slice::from_raw_parts(sid.cast::<u8>(), GetLengthSid(sid) as usize).to_vec();
        let mut text = null_mut();
        if ConvertSidToStringSidW(sid, &mut text) == 0 {
            return Err(failed());
        }
        let mut n = 0;
        while *text.add(n) != 0 {
            n += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
        LocalFree(text.cast());
        Ok((raw, s))
    }
}

fn owned_by_me(pipe: &File) -> bool {
    let Ok((mine, _)) = user_sid() else {
        return false;
    };
    let (mut owner, mut descriptor) = (null_mut(), null_mut());
    let failed = unsafe {
        GetSecurityInfo(
            pipe.as_raw_handle() as _,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    if failed != 0 {
        return false;
    }
    let same = !owner.is_null() && unsafe { EqualSid(owner, mine.as_ptr().cast_mut().cast()) } != 0;
    unsafe { LocalFree(descriptor) };
    same
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_id_reads_as_a_sid() {
        let (raw, text) = user_sid().unwrap();
        assert!(text.starts_with("S-1-"), "{text}");
        assert!(raw.len() >= 8);
    }
}
