//! Raw Win32 HID access.

use std::ffi::{CString, c_void};
use std::sync::Once;
use std::time::Duration;

use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HIDP_CAPS, HidD_FlushQueue, HidD_FreePreparsedData, HidD_GetFeature, HidD_GetInputReport,
    HidD_GetPreparsedData, HidD_SetFeature, HidD_SetOutputReport, HidP_GetCaps,
    PHIDP_PREPARSED_DATA,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE,
    INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileA, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile,
    WriteFile,
};
use windows_sys::Win32::System::IO::{
    CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED,
};
use windows_sys::Win32::System::Threading::{CreateEventA, WaitForSingleObject};

use super::Coll;

pub fn list_now() -> Vec<Coll> {
    static ONCE: Once = Once::new();
    ONCE.call_once(hidapi::HidApi::disable_device_discovery);
    let Ok(mut api) = hidapi::HidApi::new() else {
        return Vec::new();
    };
    if api.refresh_devices().is_err() {
        return Vec::new();
    }
    api.device_list()
        .map(|d| {
            let path = d.path().to_string_lossy().into_owned();
            let caps = caps(&path).unwrap_or_default();
            Coll {
                vid: d.vendor_id(),
                pid: d.product_id(),
                iface: d.interface_number(),
                page: d.usage_page(),
                usage: d.usage(),
                in_len: caps.0,
                out_len: caps.1,
                feat_len: caps.2,
                product: d.product_string().unwrap_or_default().to_string(),
                serial: d.serial_number().unwrap_or_default().to_string(),
                bluetooth: is_bluetooth(&path),
                path,
            }
        })
        .collect()
}

/// The collection hangs off a Bluetooth HID service, LE or classic.
pub fn is_bluetooth(path: &str) -> bool {
    let p = path.to_lowercase();
    p.contains("{00001812-") || p.contains("{00001124-")
}

fn open_raw(path: &str, access: u32, overlapped: bool) -> Option<HANDLE> {
    let c = CString::new(path).ok()?;
    let flags = if overlapped { FILE_FLAG_OVERLAPPED } else { 0 };
    let h = unsafe {
        CreateFileA(
            c.as_ptr() as _,
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            flags,
            std::ptr::null_mut(),
        )
    };
    (h != INVALID_HANDLE_VALUE).then_some(h)
}

/// Input, output and feature report lengths.
fn caps(path: &str) -> Option<(u16, u16, u16)> {
    let h = open_raw(path, 0, false)?;
    let mut out = None;
    unsafe {
        let mut pp: PHIDP_PREPARSED_DATA = 0;
        if HidD_GetPreparsedData(h, &mut pp) {
            let mut c: HIDP_CAPS = std::mem::zeroed();
            if HidP_GetCaps(pp, &mut c) >= 0 {
                out = Some((
                    c.InputReportByteLength,
                    c.OutputReportByteLength,
                    c.FeatureReportByteLength,
                ));
            }
            HidD_FreePreparsedData(pp);
        }
        CloseHandle(h);
    }
    out
}

/// An open HID collection.
pub struct Dev {
    h: HANDLE,
    overlapped: bool,
    pub coll: Coll,
}

unsafe impl Send for Dev {}

impl Drop for Dev {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.h) };
    }
}

impl Dev {
    /// Read and write.
    pub fn open(c: &Coll) -> Option<Self> {
        Self::with(c, GENERIC_READ | GENERIC_WRITE, true)
    }

    /// Read only: for push-only collections another app may hold.
    pub fn open_read_only(c: &Coll) -> Option<Self> {
        Self::with(c, GENERIC_READ, true)
    }

    /// No access rights: enough for feature reports, and opens on mice and keyboards.
    pub fn open_feature_only(c: &Coll) -> Option<Self> {
        Self::with(c, 0, false)
    }

    fn with(c: &Coll, access: u32, overlapped: bool) -> Option<Self> {
        open_raw(&c.path, access, overlapped).map(|h| Self {
            h,
            overlapped,
            coll: c.clone(),
        })
    }

    fn padded(&self, data: &[u8], len: u16) -> Vec<u8> {
        let mut v = data.to_vec();
        if v.len() < len as usize {
            v.resize(len as usize, 0);
        }
        v
    }

    /// True when the call just made completed or is still in flight.
    fn in_flight(started: bool) -> bool {
        started || unsafe { GetLastError() } == ERROR_IO_PENDING
    }

    /// Waits for an overlapped call; cancels it on timeout. Returns the transferred byte count.
    fn finish(&self, ov: &mut OVERLAPPED, pending: bool, timeout: Duration) -> Option<u32> {
        let mut n = 0u32;
        unsafe {
            if !pending {
                CloseHandle(ov.hEvent);
                return None;
            }
            let done =
                WaitForSingleObject(ov.hEvent, timeout.as_millis().min(u32::MAX as u128) as u32)
                    == WAIT_OBJECT_0;
            if !done {
                CancelIoEx(self.h, ov);
            }
            let ok = GetOverlappedResult(self.h, ov, &mut n, 1) != 0;
            CloseHandle(ov.hEvent);
            (done && ok).then_some(n)
        }
    }

    fn overlapped() -> OVERLAPPED {
        let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
        ov.hEvent = unsafe { CreateEventA(std::ptr::null(), 1, 0, std::ptr::null()) };
        ov
    }

    pub fn write(&self, data: &[u8]) -> bool {
        self.write_timeout(data, Duration::from_millis(500))
    }

    pub fn write_timeout(&self, data: &[u8], timeout: Duration) -> bool {
        if !self.overlapped {
            return false;
        }
        let buf = self.padded(data, self.coll.out_len);
        let mut ov = Self::overlapped();
        let started = unsafe {
            WriteFile(
                self.h,
                buf.as_ptr(),
                buf.len() as u32,
                std::ptr::null_mut(),
                &mut ov,
            ) != 0
        };
        let pending = Self::in_flight(started);
        self.finish(&mut ov, pending, timeout).is_some()
    }

    /// One input report, or `None` on timeout or error.
    pub fn read(&self, timeout: Duration) -> Option<Vec<u8>> {
        if !self.overlapped {
            return None;
        }
        let mut buf = vec![0u8; (self.coll.in_len as usize).max(65)];
        let mut ov = Self::overlapped();
        let started = unsafe {
            ReadFile(
                self.h,
                buf.as_mut_ptr() as *mut c_void as _,
                buf.len() as u32,
                std::ptr::null_mut(),
                &mut ov,
            ) != 0
        };
        let pending = Self::in_flight(started);
        let n = self.finish(&mut ov, pending, timeout)? as usize;
        buf.truncate(n);
        if buf.first() == Some(&0) {
            buf.remove(0);
        }
        Some(buf)
    }

    /// For collections without an interrupt OUT pipe: sends with HidD_SetOutputReport, then reads.
    pub fn set_output_and_read(&self, data: &[u8], timeout: Duration) -> Option<Vec<u8>> {
        let buf = self.padded(data, self.coll.out_len);
        let mut ov = Self::overlapped();
        let mut rbuf = vec![0u8; (self.coll.in_len as usize).max(65)];
        let started = unsafe {
            ReadFile(
                self.h,
                rbuf.as_mut_ptr() as _,
                rbuf.len() as u32,
                std::ptr::null_mut(),
                &mut ov,
            ) != 0
        };
        let pending = Self::in_flight(started);
        let sent = unsafe { HidD_SetOutputReport(self.h, buf.as_ptr() as _, buf.len() as u32) };
        if !sent && pending {
            unsafe { CancelIoEx(self.h, &ov) };
        }
        let n = self.finish(&mut ov, pending, timeout)? as usize;
        if !sent {
            return None;
        }
        rbuf.truncate(n);
        if rbuf.first() == Some(&0) {
            rbuf.remove(0);
        }
        Some(rbuf)
    }

    /// Drops queued input reports.
    pub fn flush(&self) {
        unsafe { HidD_FlushQueue(self.h) };
    }

    pub fn set_feature(&self, data: &[u8]) -> bool {
        let buf = self.padded(data, self.coll.feat_len);
        unsafe { HidD_SetFeature(self.h, buf.as_ptr() as _, buf.len() as u32) }
    }

    /// The feature report `id`; `[0]` is the report id.
    pub fn get_feature(&self, id: u8) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; (self.coll.feat_len as usize).max(2)];
        buf[0] = id;
        (unsafe { HidD_GetFeature(self.h, buf.as_mut_ptr() as _, buf.len() as u32) }).then_some(buf)
    }

    /// The current input report `id` over the control pipe; `[0]` is the report id.
    pub fn get_input_report(&self, id: u8) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; (self.coll.in_len as usize).max(2)];
        buf[0] = id;
        (unsafe { HidD_GetInputReport(self.h, buf.as_mut_ptr() as _, buf.len() as u32) })
            .then_some(buf)
    }
}

/// A cheap hash of the present HID and USB device interfaces: it changes when something is
/// plugged in or out, including devices without a HID interface.
pub fn fingerprint() -> u64 {
    use windows_sys::core::GUID;
    const HID: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);
    const USB_DEVICE: GUID = GUID::from_u128(0xa5dcbf10_6530_11d2_901f_00c04fb951ed);
    let mut h = 0xcbf29ce484222325u64;
    for class in [HID, USB_DEVICE] {
        let mut paths = interfaces(&class);
        paths.sort();
        for c in paths.iter().flat_map(|p| p.iter().chain([&0])) {
            h = (h ^ *c as u64).wrapping_mul(0x100000001b3);
        }
    }
    h
}

fn interfaces(class: &windows_sys::core::GUID) -> Vec<Vec<u16>> {
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
        CM_Get_Device_Interface_ListW, CR_SUCCESS,
    };
    let mut len = 0u32;
    let mut list = Vec::new();
    unsafe {
        if CM_Get_Device_Interface_List_SizeW(
            &mut len,
            class,
            std::ptr::null(),
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        ) != CR_SUCCESS
        {
            return Vec::new();
        }
        list.resize(len as usize, 0u16);
        if CM_Get_Device_Interface_ListW(
            class,
            std::ptr::null(),
            list.as_mut_ptr(),
            len,
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        ) != CR_SUCCESS
        {
            return Vec::new();
        }
    }
    list.split(|&c| c == 0)
        .filter(|p| !p.is_empty())
        .map(<[u16]>::to_vec)
        .collect()
}

/// CTL_CODE(FILE_DEVICE_KEYBOARD, 100, METHOD_OUT_DIRECT, FILE_ANY_ACCESS).
const IOCTL_HID_GET_FEATURE: u32 = 0x000B_0192;

/// A numbered 2-byte feature report, read with an exact-size buffer.
pub fn feature_byte(c: &Coll, id: u8) -> Option<u8> {
    let path = CString::new(c.path.as_str()).ok()?;
    unsafe {
        let h = CreateFileA(
            path.as_ptr() as _,
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut buf = [id, 0xFF];
        let mut ov: OVERLAPPED = std::mem::zeroed();
        ov.hEvent = CreateEventA(std::ptr::null(), 1, 0, std::ptr::null());
        let mut got = 0u32;
        let p = buf.as_mut_ptr();
        let mut ok = DeviceIoControl(
            h,
            IOCTL_HID_GET_FEATURE,
            p as _,
            2,
            p as _,
            2,
            &mut got,
            &mut ov,
        ) != 0;
        if !ok && GetLastError() == ERROR_IO_PENDING {
            if WaitForSingleObject(ov.hEvent, 200) != WAIT_OBJECT_0 {
                CancelIoEx(h, &ov);
            }
            ok = GetOverlappedResult(h, &ov, &mut got, 1) != 0;
        }
        CloseHandle(ov.hEvent);
        CloseHandle(h);
        (ok && got == 2 && buf[0] == id).then_some(buf[1])
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn bluetooth_paths_name_the_hid_service() {
        assert!(super::is_bluetooth(
            r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&02046d_PID&b023#9&1&0000#{x}"
        ));
        assert!(!super::is_bluetooth(
            r"\\?\HID#VID_046D&PID_C547&MI_02&Col01#8&1&0&0000#{x}"
        ));
    }
}
