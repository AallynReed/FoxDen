//! The app's pipe: one connection per call, to a server run by this same user.

use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::protocol::Relay;

#[cfg(target_os = "linux")]
#[path = "pipe/linux.rs"]
mod system;
#[cfg(windows)]
#[path = "pipe/windows.rs"]
mod system;
use system::{Stream, app_running, open, pipe_name};

pub const NOT_RUNNING: &str = "FoxDen isn't running. Start FoxDen and try again.";
pub const TURNED_OFF: &str = "Turn on AI assistant access in FoxDen's Settings.";
const SILENT: &str = "FoxDen didn't answer in time.";
const CLOSED: &str = "FoxDen closed the connection.";

const TIMEOUT: Duration = Duration::from_secs(20);
/// A fan proposal waits up to three minutes for the person at the PC, then for the service.
// Under the common 60 s client limit; the request stays on screen after this.
const APPROVAL: Duration = Duration::from_secs(50);
const PENDING: &str = "Still waiting: the person at this PC hasn't answered yet. The request stays on screen for up to 3 minutes. Call get_fan_config later and read last_proposal for the outcome.";
const PENDING_SETTINGS: &str = "Still waiting: the person at this PC hasn't answered yet. The request stays on screen for up to 3 minutes. Call get_settings later and read last_request for the outcome.";
/// How often a waiting call tells the client it is still going.
const PENDING_MIC: &str = "Still waiting: the person at this PC may not have answered yet, or FoxDen is still recording and measuring. The request stays on screen for up to 3 minutes. Call get_audio later: last_recording_request holds the outcome and, once done, the result.";
const PENDING_VMIC: &str = "Still waiting: the person at this PC may not have answered yet, or VB-Audio's setup is still running. The request stays on screen for up to 3 minutes. Call get_audio later and read virtual_mic.last_request for the outcome.";
const PENDING_MACROS: &str = "Still waiting: the person at this PC hasn't answered yet. The request stays on screen for up to 3 minutes. Call list_macros later and read last_request for the outcome.";
const TICK: Duration = Duration::from_secs(10);
const MAX_REPLY: u64 = 4 * 1024 * 1024;

pub struct AppPipe {
    name: Result<String, String>,
    app_running: fn() -> bool,
}

impl AppPipe {
    pub fn new() -> Self {
        Self::with_name(pipe_name(), app_running)
    }

    #[cfg(test)]
    pub fn with(name: String, app_running: fn() -> bool) -> Self {
        Self::with_name(Ok(name), app_running)
    }

    fn with_name(name: Result<String, String>, app_running: fn() -> bool) -> Self {
        AppPipe { name, app_running }
    }
}

impl Relay for AppPipe {
    fn call(&mut self, tool: &str, args: &Value, client: &str, waiting: &mut dyn FnMut()) -> Result<String, String> {
        let name = self.name.clone()?;
        let pipe = match open(&name) {
            Ok(pipe) => pipe,
            Err(Gone) if (self.app_running)() => return Err(TURNED_OFF.into()),
            Err(Gone) => return Err(NOT_RUNNING.into()),
            Err(Other(e)) => return Err(e),
        };
        let line = request(tool, args, client);
        let pending = match tool {
            "propose_fan_curves" | "set_fan_curve" | "remove_fan_curve" | "set_fan_rule" => Some(PENDING),
            "set_settings" | "close_conflicts" => Some(PENDING_SETTINGS),
            "analyze_mic" | "auto_tune_mic" => Some(PENDING_MIC),
            "install_virtual_mic" | "remove_virtual_mic" => Some(PENDING_VMIC),
            "save_macro" | "play_macro" | "set_macros_enabled" | "add_macro_preset" | "store_macro_on_mouse" | "reset_mouse_button" => {
                Some(PENDING_MACROS)
            }
            _ => None,
        };
        let timeout = if pending.is_some() { APPROVAL } else { TIMEOUT };
        let reply = match exchange(pipe, line, timeout, waiting) {
            Err(e) if e == SILENT && pending.is_some() => return Ok(pending.unwrap_or_default().into()),
            r => r?,
        };
        let reply: Value = serde_json::from_str(&reply)
            .map_err(|_| "FoxDen sent a reply that makes no sense.".to_string())?;
        match (reply.get("ok"), reply["error"].as_str()) {
            (_, Some(e)) => Err(e.to_string()),
            (Some(Value::String(text)), _) => Ok(text.clone()),
            (Some(v), _) => Ok(serde_json::to_string_pretty(v).unwrap_or_default()),
            (None, None) => Err("FoxDen sent a reply that makes no sense.".into()),
        }
    }
}

/// One request line; the app shows `client` when it asks the person at the PC.
fn request(tool: &str, args: &Value, client: &str) -> String {
    json!({"tool": tool, "args": args, "client": client}).to_string()
}

enum Failure {
    Gone,
    Other(String),
}
use Failure::{Gone, Other};

/// Writes the request and waits a bounded time for the line that answers it.
fn exchange(pipe: Stream, line: String, timeout: Duration, waiting: &mut dyn FnMut()) -> Result<String, String> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("foxden-mcp-call".into())
        .spawn(move || {
            let _ = tx.send(talk(&pipe, &line));
        })
        .map_err(|e| e.to_string())?;
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left.min(TICK)) {
            Ok(reply) => return reply,
            Err(mpsc::RecvTimeoutError::Timeout) if !left.is_zero() => waiting(),
            Err(_) => return Err(SILENT.to_string()),
        }
    }
}

fn talk(pipe: &Stream, line: &str) -> Result<String, String> {
    let closed = |_| CLOSED.to_string();
    (&*pipe).write_all(format!("{line}\n").as_bytes()).map_err(closed)?;
    let mut reply = Vec::new();
    BufReader::new(pipe).take(MAX_REPLY).read_until(b'\n', &mut reply).map_err(closed)?;
    match reply.pop() {
        Some(b'\n') => String::from_utf8(reply).map_err(|_| "FoxDen sent a reply that is not text.".into()),
        _ => Err(CLOSED.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_names_the_client() {
        let line: Value = serde_json::from_str(&request("propose_fan_curves", &json!({"reason": "r"}), "Zed")).unwrap();
        assert_eq!(line, json!({"tool": "propose_fan_curves", "args": {"reason": "r"}, "client": "Zed"}));
    }
}
