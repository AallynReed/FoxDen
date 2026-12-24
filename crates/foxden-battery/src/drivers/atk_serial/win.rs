use windows_sys::Win32::Devices::Communication::{
    COMMTIMEOUTS, DCB, GetCommState, NOPARITY, ONESTOPBIT, PURGE_RXCLEAR, PURGE_TXCLEAR, PurgeComm,
    SetCommState, SetCommTimeouts,
};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    DICS_FLAG_GLOBAL, DIGCF_PRESENT, DIREG_DEV, GUID_DEVCLASS_PORTS, SP_DEVINFO_DATA,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceInstanceIdW, SetupDiOpenDevRegKey,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, OPEN_EXISTING, ReadFile, WriteFile};
use windows_sys::Win32::System::Registry::{HKEY, KEY_READ, REG_SZ, RegCloseKey, RegQueryValueExW};

use super::{MODELS, Model, VID};
use crate::drivers::bt::nodes::{from_wide, wide};

/// COM port names of the supported headsets.
pub fn ports() -> Vec<(String, Model)> {
    let set = unsafe {
        SetupDiGetClassDevsW(
            &GUID_DEVCLASS_PORTS,
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT,
        )
    };
    if set == -1 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut dd: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
    dd.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
    let mut i = 0;
    while unsafe { SetupDiEnumDeviceInfo(set, i, &mut dd) } != 0 {
        i += 1;
        let mut id = [0u16; 512];
        if unsafe {
            SetupDiGetDeviceInstanceIdW(
                set,
                &dd,
                id.as_mut_ptr(),
                id.len() as u32,
                std::ptr::null_mut(),
            )
        } == 0
        {
            continue;
        }
        let id = from_wide(&id).to_uppercase();
        let Some(model) = MODELS
            .iter()
            .find(|m| id.contains(&format!("VID_{VID:04X}&PID_{:04X}", m.0)))
        else {
            continue;
        };
        let key: HKEY =
            unsafe { SetupDiOpenDevRegKey(set, &dd, DICS_FLAG_GLOBAL, 0, DIREG_DEV, KEY_READ) };
        if key as isize == -1 || key.is_null() {
            continue;
        }
        let mut name = [0u16; 32];
        let mut size = ((name.len() - 1) * 2) as u32;
        let mut ty = 0;
        let name_w = wide("PortName");
        let r = unsafe {
            RegQueryValueExW(
                key,
                name_w.as_ptr(),
                std::ptr::null(),
                &mut ty,
                name.as_mut_ptr() as *mut u8,
                &mut size,
            )
        };
        unsafe { RegCloseKey(key) };
        if r == 0 && ty == REG_SZ {
            out.push((from_wide(&name), *model));
        }
    }
    unsafe { SetupDiDestroyDeviceInfoList(set) };
    out
}

pub struct Port(HANDLE);

impl Drop for Port {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

impl Port {
    /// Fails while the vendor app holds the port.
    pub fn open(name: &str) -> Option<Self> {
        let path = wide(&format!("\\\\.\\{name}"));
        let h = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let port = Port(h);
        let mut dcb: DCB = unsafe { std::mem::zeroed() };
        dcb.DCBlength = size_of::<DCB>() as u32;
        if unsafe { GetCommState(h, &mut dcb) } == 0 {
            return None;
        }
        dcb.BaudRate = 9600;
        dcb.ByteSize = 8;
        dcb.Parity = NOPARITY;
        dcb.StopBits = ONESTOPBIT;
        // Binary mode, DTR and RTS on, no flow control.
        dcb._bitfield = 0x0001 | (1 << 4) | (1 << 12);
        let to = COMMTIMEOUTS {
            ReadIntervalTimeout: 50,
            ReadTotalTimeoutMultiplier: 0,
            ReadTotalTimeoutConstant: 300,
            WriteTotalTimeoutMultiplier: 0,
            WriteTotalTimeoutConstant: 300,
        };
        if unsafe { SetCommState(h, &dcb) } == 0 || unsafe { SetCommTimeouts(h, &to) } == 0 {
            return None;
        }
        unsafe { PurgeComm(h, PURGE_RXCLEAR | PURGE_TXCLEAR) };
        Some(port)
    }

    pub fn write(&mut self, data: &[u8]) -> bool {
        let mut n = 0;
        let ok = unsafe {
            WriteFile(
                self.0,
                data.as_ptr(),
                data.len() as u32,
                &mut n,
                std::ptr::null_mut(),
            )
        };
        ok != 0 && n as usize == data.len()
    }

    /// Bytes read, 0 when none came in time.
    pub fn read(&mut self, buf: &mut [u8]) -> Option<usize> {
        let mut n = 0;
        let ok = unsafe {
            ReadFile(
                self.0,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut n,
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then(|| (n as usize).min(buf.len()))
    }
}
