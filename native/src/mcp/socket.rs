//! The socket, in the folder only this user can open.

use std::fs;
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use super::{Handler, IDLE, MAX_CLIENTS, serve_client};
use crate::linux;
use crate::state::lock;

/// Which foxden-mcp derives the same way.
pub fn pipe_name() -> Result<String, String> {
    let path = linux::runtime_file("foxden-ai.sock").ok_or("XDG_RUNTIME_DIR is not set, so AI assistants cannot reach FoxDen")?;
    Ok(path.to_string_lossy().into_owned())
}

struct Conn {
    thread: JoinHandle<()>,
    stream: UnixStream,
}

pub struct Server {
    name: String,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Server {
    pub fn start(name: String, handler: Handler) -> Result<Server, String> {
        // Only one FoxDen runs, so a socket that is there was left by one that was killed.
        let _ = fs::remove_file(&name);
        let listener = UnixListener::bind(&name).map_err(|e| format!("cannot open the AI socket: {e}"))?;
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let thread = thread::Builder::new()
            .name("foxden-ai-pipe".into())
            .spawn(move || accept(&listener, &s, &handler))
            .map_err(|e| e.to_string())?;
        Ok(Server { name, stop, thread })
    }

    pub fn stop(self) {
        self.stop.store(true, Ordering::SeqCst);
        // Unblocks `accept`.
        let _ = UnixStream::connect(&self.name);
        let _ = self.thread.join();
        let _ = fs::remove_file(&self.name);
    }
}

fn accept(listener: &UnixListener, stop: &Arc<AtomicBool>, handler: &Handler) {
    let conns: Mutex<Vec<Conn>> = Mutex::default();
    for stream in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream else { continue };
        let mut list = lock(&conns);
        list.retain(|c| !c.thread.is_finished());
        // Reads give up after this, which ends a client that sends nothing.
        if list.len() >= MAX_CLIENTS || stream.set_read_timeout(Some(IDLE)).is_err() {
            continue;
        }
        let Ok(kept) = stream.try_clone() else { continue };
        let (stop, handler) = (stop.clone(), handler.clone());
        let spawned = thread::Builder::new()
            .name("foxden-ai-client".into())
            .spawn(move || {
                serve_client(&stream, &Mutex::new(None::<Instant>), &stop, &handler);
                // The kept copy would hold the connection open.
                let _ = stream.shutdown(Shutdown::Both);
            });
        if let Ok(thread) = spawned {
            list.push(Conn { thread, stream: kept });
        }
    }
    for conn in lock(&conns).iter() {
        let _ = conn.stream.shutdown(Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};

    use super::super::MAX_LINE;
    use super::*;

    fn try_ask(stream: &UnixStream, line: &str) -> Option<String> {
        (&*stream).write_all(format!("{line}\n").as_bytes()).ok()?;
        let mut out = String::new();
        BufReader::new(stream).read_line(&mut out).ok()?;
        (!out.is_empty()).then_some(out)
    }

    #[test]
    fn the_socket_serves_lines_and_closes_with_the_setting() {
        let name = std::env::temp_dir().join(format!("foxden-ai-{}.sock", std::process::id()));
        fs::write(&name, "left behind").unwrap();
        let name = name.to_string_lossy().into_owned();
        let server = Server::start(name.clone(), Arc::new(|line: &str| format!("echo {line}"))).unwrap();
        let open = || UnixStream::connect(&name).unwrap();
        let first = open();
        assert_eq!(try_ask(&first, "hi").as_deref(), Some("echo hi\n"));
        assert!(try_ask(&open(), &"x".repeat(MAX_LINE + 10)).unwrap().contains("too long"));

        thread::sleep(IDLE * 2);
        assert_eq!(try_ask(&first, "late"), None);
        let busy: Vec<_> = (0..MAX_CLIENTS).map(|_| open()).collect();
        assert!(try_ask(&busy[MAX_CLIENTS - 1], "again").is_some());
        assert_eq!(try_ask(&open(), "full"), None);

        server.stop();
        assert_eq!(try_ask(&busy[0], "after"), None);
        assert!(UnixStream::connect(&name).is_err());
    }
}
