//! The vendor driver's API library: found through its registration, loaded from there.

use crate::{Link, Session, proto};
use std::ffi::{CStr, c_char};
use std::mem::transmute;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, FreeLibrary, HANDLE, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const REGISTRATION: &str =
    r"SOFTWARE\Classes\CLSID\{024D0372-641F-4B7B-8140-F4DFE458C982}\InprocServer32";
/// Recipient of a vendor request: the interface.
const INTERFACE: u32 = 1;
const DONE_LEN: u32 = 64;
const NOTE_LEN: u32 = 1024;
const ALL_NOTES: u32 = u32::MAX;
const REPLY_WAIT: Duration = Duration::from_secs(1);

type Count = unsafe extern "C" fn() -> u32;
type Open = unsafe extern "C" fn(u32, *mut u32) -> u32;
type Close = unsafe extern "C" fn(u32) -> u32;
type GetProperties = unsafe extern "C" fn(u32, *mut Properties) -> u32;
type GetDriver = unsafe extern "C" fn(*mut Driver) -> u32;
type Out = unsafe extern "C" fn(u32, u32, u32, u32, u32, u16, u16, *const u8, *mut u8, u32) -> u32;
type In = unsafe extern "C" fn(u32, u32, u32, u32, u32, u16, u16, *mut u8, *mut u8, u32) -> u32;
type Register = unsafe extern "C" fn(u32, u32, HANDLE, u32) -> u32;
type ReadNote = unsafe extern "C" fn(u32, *mut u32, *mut u8, u32, *mut u32) -> u32;
type StatusText = unsafe extern "C" fn(u32) -> *const c_char;

#[repr(C)]
struct Properties {
    vid: i32,
    pid: i32,
    revision: i32,
    serial: [u16; 128],
    manufacturer: [u16; 128],
    model: [u16; 128],
    flags: i32,
    extra: [u16; 128],
}

#[repr(C)]
#[derive(Default)]
struct Driver {
    api_major: u32,
    api_minor: u32,
    major: u32,
    minor: u32,
    patch: u32,
    flags: u32,
}

struct Api {
    module: HMODULE,
    enumerate: Count,
    count: Count,
    open: Open,
    close: Close,
    properties: GetProperties,
    driver: GetDriver,
    out: Out,
    input: In,
    register: Register,
    read_note: ReadNote,
    status: StatusText,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Where the installed driver registered its API library.
fn registered() -> Option<PathBuf> {
    let key = wide(REGISTRATION);
    let mut buf = [0u16; 520];
    let mut size = size_of_val(&buf) as u32;
    // SAFETY: `buf` is `size` bytes long and the key is nul terminated.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            null(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0)?;
    let path = PathBuf::from(String::from_utf16(&buf[..len]).ok()?);
    (path.is_absolute() && path.is_file()).then_some(path)
}

impl Api {
    fn load(path: &Path) -> Result<Api, String> {
        let name = wide(&path.to_string_lossy());
        // SAFETY: `name` is nul terminated; the flags keep the search to the library's own
        // folder and System32.
        let module = unsafe {
            LoadLibraryExW(
                name.as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            return Err("the driver's API library did not load".into());
        }
        macro_rules! symbol {
            ($name:literal, $ty:ty) => {{
                // SAFETY: `module` is loaded and the name is nul terminated.
                match unsafe { GetProcAddress(module, concat!($name, "\0").as_ptr()) } {
                    // SAFETY: the driver exports this name with the signature of the field's type.
                    Some(f) => unsafe { transmute::<unsafe extern "system" fn() -> isize, $ty>(f) },
                    None => {
                        // SAFETY: nothing from the module is in use yet.
                        unsafe { FreeLibrary(module) };
                        return Err(concat!("the driver lacks ", $name).into());
                    }
                }
            }};
        }
        Ok(Api {
            module,
            enumerate: symbol!("TUSBAUDIO_EnumerateDevices", Count),
            count: symbol!("TUSBAUDIO_GetDeviceCount", Count),
            open: symbol!("TUSBAUDIO_OpenDeviceByIndex", Open),
            close: symbol!("TUSBAUDIO_CloseDevice", Close),
            properties: symbol!("TUSBAUDIO_GetDeviceProperties", GetProperties),
            driver: symbol!("TUSBAUDIO_GetDriverInfo", GetDriver),
            out: symbol!("TUSBAUDIO_ClassVendorRequestOut", Out),
            input: symbol!("TUSBAUDIO_ClassVendorRequestIn", In),
            register: symbol!("TUSBAUDIO_RegisterDeviceNotification", Register),
            read_note: symbol!("TUSBAUDIO_ReadDeviceNotification", ReadNote),
            status: symbol!("TUSBAUDIO_StatusCodeStringA", StatusText),
        })
    }

    fn error(&self, status: u32) -> String {
        // SAFETY: the driver returns a static nul terminated string, or null.
        let text = unsafe { (self.status)(status) };
        if text.is_null() {
            return format!("driver status {status:#010x}");
        }
        // SAFETY: checked non-null above.
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned()
    }

    fn check(&self, status: u32) -> Result<(), String> {
        if status == 0 {
            Ok(())
        } else {
            Err(self.error(status))
        }
    }
}

impl Drop for Api {
    fn drop(&mut self) {
        // SAFETY: every `Mixer` borrows the `Api`, so none outlives it.
        unsafe { FreeLibrary(self.module) };
    }
}

struct Mixer<'a> {
    api: &'a Api,
    handle: u32,
    event: HANDLE,
}

impl<'a> Mixer<'a> {
    fn open(api: &'a Api, index: u32) -> Result<Self, String> {
        let mut handle = 0;
        // SAFETY: `handle` is a valid out pointer.
        api.check(unsafe { (api.open)(index, &mut handle) })?;
        // SAFETY: an unnamed auto-reset event.
        let event = unsafe { CreateEventW(null(), 0, 0, null()) };
        let mixer = Mixer { api, handle, event };
        if event.is_null() {
            return Err("no event".into());
        }
        // SAFETY: both handles are open.
        api.check(unsafe { (api.register)(handle, ALL_NOTES, event, 0) })?;
        Ok(mixer)
    }

    fn ids(&self) -> Result<(u16, u16), String> {
        // SAFETY: all-zero is a valid `Properties`.
        let mut p: Properties = unsafe { std::mem::zeroed() };
        // SAFETY: `p` is the structure the driver fills.
        self.api
            .check(unsafe { (self.api.properties)(self.handle, &mut p) })?;
        Ok((p.vid as u16, p.pid as u16))
    }

    /// Whether a queued notification says a reply is ready.
    fn reply_ready(&mut self) -> bool {
        let mut ready = false;
        loop {
            let (mut kind, mut len) = (0u32, 0u32);
            let mut note = [0u8; NOTE_LEN as usize];
            // SAFETY: `note` is `NOTE_LEN` bytes and the out pointers are valid.
            let status = unsafe {
                (self.api.read_note)(
                    self.handle,
                    &mut kind,
                    note.as_mut_ptr(),
                    NOTE_LEN,
                    &mut len,
                )
            };
            if status != 0 {
                return ready;
            }
            ready |= len == 6 && note[..3] == [1, 1, 1];
        }
    }
}

impl Link for Mixer<'_> {
    fn out(&mut self, request: u8, data: &[u8]) -> Result<(), String> {
        let mut done = [0u8; DONE_LEN as usize];
        // SAFETY: `data` and `done` are as long as the lengths passed with them.
        let status = unsafe {
            (self.api.out)(
                self.handle,
                INTERFACE,
                0,
                request.into(),
                0,
                0,
                data.len() as u16,
                data.as_ptr(),
                done.as_mut_ptr(),
                DONE_LEN,
            )
        };
        self.api.check(status)
    }

    fn input(&mut self, request: u8, len: usize) -> Result<Vec<u8>, String> {
        let mut data = vec![0u8; len];
        let mut done = [0u8; DONE_LEN as usize];
        // SAFETY: `data` and `done` are as long as the lengths passed with them.
        let status = unsafe {
            (self.api.input)(
                self.handle,
                INTERFACE,
                0,
                request.into(),
                0,
                0,
                len as u16,
                data.as_mut_ptr(),
                done.as_mut_ptr(),
                DONE_LEN,
            )
        };
        self.api.check(status)?;
        let got = u32::from_le_bytes([done[0], done[1], done[2], done[3]]) as usize;
        data.truncate(got.min(len));
        Ok(data)
    }

    fn wait(&mut self) -> bool {
        let end = Instant::now() + REPLY_WAIT;
        loop {
            // SAFETY: the event stays open for as long as `self`.
            unsafe { WaitForSingleObject(self.event, 50) };
            if self.reply_ready() {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
        }
    }
}

impl Drop for Mixer<'_> {
    fn drop(&mut self) {
        // SAFETY: both were opened in `open` and are closed once.
        unsafe {
            (self.api.close)(self.handle);
            if !self.event.is_null() {
                CloseHandle(self.event);
            }
        }
    }
}

/// What the driver and every connected mixer report, one line each. `library` names the API
/// library to load in place of the registered one.
pub fn report(library: Option<&Path>) -> Vec<String> {
    let path = match library.map(Path::to_path_buf).or_else(registered) {
        Some(p) => p,
        None => return vec!["driver: the TC-Helicon GoXLR driver is not installed".into()],
    };
    let api = match Api::load(&path) {
        Ok(api) => api,
        Err(e) => return vec![format!("driver: {e}")],
    };
    let mut out = Vec::new();
    // SAFETY: neither call takes arguments.
    let (listed, count) = unsafe { ((api.enumerate)(), (api.count)()) };
    if let Err(e) = api.check(listed) {
        out.push(format!("driver: could not list devices, {e}"));
    }
    let mut driver = Driver::default();
    // SAFETY: `driver` is the structure the driver fills.
    match api.check(unsafe { (api.driver)(&mut driver) }) {
        Ok(()) => out.push(format!(
            "driver: {}.{}.{}, api {}.{}",
            driver.major, driver.minor, driver.patch, driver.api_major, driver.api_minor
        )),
        Err(e) => out.push(format!("driver: version unreadable, {e}")),
    }
    out.push(format!("mixers: {count}"));
    for index in 0..count {
        let mixer = match Mixer::open(&api, index) {
            Ok(m) => m,
            Err(e) => {
                out.push(format!("mixer {index}: did not open, {e}"));
                continue;
            }
        };
        let name = match mixer.ids() {
            Ok((proto::VID, pid)) if proto::model(pid).is_some() => {
                out.push(format!(
                    "mixer {index}: {} ({pid:04x})",
                    proto::model(pid).unwrap()
                ));
                true
            }
            Ok((vid, pid)) => {
                out.push(format!(
                    "mixer {index}: unknown device {vid:04x}:{pid:04x}, left alone"
                ));
                false
            }
            Err(e) => {
                out.push(format!("mixer {index}: no properties, {e}"));
                false
            }
        };
        if !name {
            continue;
        }
        match Session::start(mixer) {
            Ok(mut session) => out.extend(session.describe()),
            Err(e) => out.push(format!("mixer {index}: no command channel, {e}")),
        }
    }
    out
}
