//! The named pipe, open to this Windows account alone.

use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::IO::CancelSynchronousIo;
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::{Handler, IDLE, MAX_CLIENTS, MAX_LINE, serve_client};
use crate::log;
use crate::state::lock;

type Idle = Arc<Mutex<Option<Instant>>>;

/// `\\.\pipe\foxden-app-<SID>`, which foxden-mcp.exe derives the same way.
pub fn pipe_name() -> Result<String, String> {
    Ok(format!(r"\\.\pipe\foxden-app-{}", user_sid()?))
}

fn user_sid() -> Result<String, String> {
    let failed = || format!("cannot read this account's id: {}", std::io::Error::last_os_error());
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
        Ok(s)
    }
}

struct Conn {
    thread: JoinHandle<()>,
    idle: Idle,
}

pub struct Server {
    name: String,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Server {
    pub fn start(name: String, handler: Handler) -> Result<Server, String> {
        // Clients of a server just stopped may still hold the name for a moment.
        let mut first = create(&name, true);
        for _ in 0..10 {
            if first.is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(200));
            first = create(&name, true);
        }
        let first = first?;
        let stop = Arc::new(AtomicBool::new(false));
        let (n, s) = (name.clone(), stop.clone());
        let thread = thread::Builder::new()
            .name("foxden-ai-pipe".into())
            .spawn(move || accept(&n, first, &s, &handler))
            .map_err(|e| e.to_string())?;
        Ok(Server { name, stop, thread })
    }

    pub fn stop(self) {
        self.stop.store(true, Ordering::SeqCst);
        wake(&self.name);
        let _ = self.thread.join();
    }
}

/// Only this user may open or add to the pipe, and it is named as the owner even when elevated.
fn create(name: &str, first: bool) -> Result<File, String> {
    let sid = user_sid()?;
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() };
    let (name_w, access_w) = (wide(name), wide(&format!("O:{sid}D:P(A;;FA;;;{sid})")));
    let mut descriptor = null_mut();
    let converted = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(access_w.as_ptr(), SDDL_REVISION_1, &mut descriptor, null_mut())
    };
    if converted == 0 {
        return Err(format!("cannot build the access list of the AI pipe: {}", std::io::Error::last_os_error()));
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    let first_flag = if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
    let handle = unsafe {
        CreateNamedPipeW(
            name_w.as_ptr(),
            PIPE_ACCESS_DUPLEX | first_flag,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            MAX_LINE as u32,
            MAX_LINE as u32,
            0,
            &attributes,
        )
    };
    let e = std::io::Error::last_os_error();
    unsafe { LocalFree(descriptor) };
    if handle == INVALID_HANDLE_VALUE {
        return Err(format!("cannot open the AI pipe: {e}"));
    }
    Ok(unsafe { File::from_raw_handle(handle as _) })
}

fn connect(pipe: &File) -> bool {
    let ok = unsafe { ConnectNamedPipe(pipe.as_raw_handle() as _, null_mut()) };
    ok != 0 || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED
}

/// Unblocks `accept` by connecting to it.
fn wake(name: &str) {
    for _ in 0..100 {
        match OpenOptions::new().read(true).write(true).open(name) {
            Err(e) if e.raw_os_error() == Some(231) => thread::sleep(Duration::from_millis(20)),
            Err(e) if e.kind() == ErrorKind::NotFound => return,
            _ => return,
        }
    }
}

fn accept(name: &str, first: File, stop: &Arc<AtomicBool>, handler: &Handler) {
    let conns: Arc<Mutex<Vec<Conn>>> = Arc::default();
    let reaper = {
        let (conns, stop) = (conns.clone(), stop.clone());
        thread::Builder::new().name("foxden-ai-reap".into()).spawn(move || reap(&conns, &stop))
    };
    let mut listener = first;
    while !stop.load(Ordering::SeqCst) {
        let connected = connect(&listener);
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let next = match create(name, false) {
            Ok(next) => next,
            Err(e) => {
                log::warn("ai", e);
                thread::sleep(Duration::from_secs(1));
                continue;
            }
        };
        let pipe = std::mem::replace(&mut listener, next);
        if !connected {
            continue;
        }
        let mut list = lock(&conns);
        list.retain(|c| !c.thread.is_finished());
        if list.len() >= MAX_CLIENTS {
            continue;
        }
        let idle: Idle = Arc::new(Mutex::new(Some(Instant::now())));
        let (mine, stop, handler) = (idle.clone(), stop.clone(), handler.clone());
        let spawned = thread::Builder::new()
            .name("foxden-ai-client".into())
            .spawn(move || serve_client(&pipe, &mine, &stop, &handler));
        if let Ok(thread) = spawned {
            list.push(Conn { thread, idle });
        }
    }
    drop(listener);
    if let Ok(reaper) = reaper {
        let _ = reaper.join();
    }
}

/// Ends the reads of clients idle too long, and of every client once the server stops.
fn reap(conns: &Mutex<Vec<Conn>>, stop: &AtomicBool) {
    loop {
        thread::sleep(Duration::from_millis(200));
        let stopping = stop.load(Ordering::SeqCst);
        for conn in lock(conns).iter() {
            let idle = lock(&conn.idle);
            let waiting = idle.is_some_and(|since| stopping || since.elapsed() > IDLE);
            if waiting && !conn.thread.is_finished() {
                unsafe { CancelSynchronousIo(conn.thread.as_raw_handle() as _) };
            }
        }
        if stopping {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};

    use super::*;

    fn open(name: &str) -> File {
        for _ in 0..200 {
            match OpenOptions::new().read(true).write(true).open(name) {
                Ok(f) => return f,
                Err(_) => thread::sleep(Duration::from_millis(10)),
            }
        }
        panic!("cannot open {name}");
    }

    /// The pipe's owner and access list as the system reports them.
    fn access_of(pipe: &File) -> String {
        use windows_sys::Win32::Security::Authorization::{
            ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SE_KERNEL_OBJECT,
        };
        use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION};
        let what = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
        let mut descriptor = null_mut();
        let failed = unsafe {
            GetSecurityInfo(pipe.as_raw_handle() as _, SE_KERNEL_OBJECT, what, null_mut(), null_mut(), null_mut(), null_mut(), &mut descriptor)
        };
        assert_eq!(failed, 0);
        let (mut text, mut len) = (null_mut(), 0);
        let converted = unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(descriptor, SDDL_REVISION_1, what, &mut text, &mut len)
        };
        assert_ne!(converted, 0);
        let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len as usize) });
        unsafe {
            LocalFree(text.cast());
            LocalFree(descriptor);
        }
        s.trim_end_matches('\0').to_string()
    }

    /// `sddl` as the system writes it back, with well-known accounts shown by alias.
    fn normalised(sddl: &str) -> String {
        use windows_sys::Win32::Security::Authorization::{
            ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        };
        use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION};
        let wide: Vec<u16> = sddl.encode_utf16().chain([0]).collect();
        let mut descriptor = null_mut();
        let parsed = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(wide.as_ptr(), SDDL_REVISION_1, &mut descriptor, null_mut())
        };
        assert_ne!(parsed, 0);
        let what = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
        let (mut text, mut len) = (null_mut(), 0);
        let converted = unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(descriptor, SDDL_REVISION_1, what, &mut text, &mut len)
        };
        assert_ne!(converted, 0);
        let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len as usize) });
        unsafe {
            LocalFree(text.cast());
            LocalFree(descriptor);
        }
        s.trim_end_matches('\0').to_string()
    }

    fn try_ask(pipe: &File, line: &str) -> Option<String> {
        (&*pipe).write_all(format!("{line}\n").as_bytes()).ok()?;
        let mut out = String::new();
        BufReader::new(pipe).read_line(&mut out).ok()?;
        (!out.is_empty()).then_some(out)
    }

    #[test]
    fn the_pipe_serves_lines_and_closes_with_the_setting() {
        let name = format!(r"\\.\pipe\foxden-app-test-{}", std::process::id());
        let server = Server::start(name.clone(), Arc::new(|line: &str| format!("echo {line}"))).unwrap();
        assert!(create(&name, true).is_err());
        let pipe = open(&name);
        assert_eq!(access_of(&pipe), normalised(&format!("O:{0}D:P(A;;FA;;;{0})", user_sid().unwrap())));
        assert_eq!(try_ask(&pipe, "hi").as_deref(), Some("echo hi\n"));
        let long = "x".repeat(MAX_LINE + 10);
        assert!(try_ask(&open(&name), &long).unwrap().contains("too long"));

        let mut idle: Vec<File> = (0..MAX_CLIENTS - 1).map(|_| open(&name)).collect();
        assert_eq!(try_ask(&open(&name), "full"), None);
        idle.clear();
        thread::sleep(IDLE * 2);
        assert_eq!(try_ask(&pipe, "late"), None);
        assert!(try_ask(&open(&name), "again").is_some());

        let held = open(&name);
        server.stop();
        assert_eq!(try_ask(&held, "after"), None);
        let gone = OpenOptions::new().read(true).write(true).open(&name);
        assert!(gone.is_err());
    }
}
