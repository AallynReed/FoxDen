//! What draws the window: a graphics card, or the processor when that is switched off or fails.

use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::PathBuf;
use std::pin::pin;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use slint::wgpu_30::{WGPUConfiguration, WGPUSettings, wgpu};
use slint::{BackendSelector, GraphicsAPI, PlatformError, RenderingState, Timer};

use crate::state::lock;

/// What the window is drawn with.
const API: wgpu::Backends = if cfg!(windows) { wgpu::Backends::DX12 } else { wgpu::Backends::VULKAN };
/// Tells a new copy to wait for the one that started it to leave.
pub const RESTARTED: &str = "--restarted";
const AFTER_FAILURE: &str = "--gpu-failed";

static ON: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);
/// The card stopped working while a window was open.
static LOST: AtomicBool = AtomicBool::new(false);
/// The settings this copy started with.
static STARTED: Mutex<(bool, String)> = Mutex::new((false, String::new()));

/// This file exists while a card is being tried, so after a driver crash the next start uses the processor.
fn mark() -> PathBuf {
    crate::config::dir().join("gpu-starting")
}

fn set_mark() {
    let _ = fs::create_dir_all(crate::config::dir());
    let _ = fs::write(mark(), "");
}

pub fn clear_mark() {
    if ON.load(Ordering::Relaxed) {
        let _ = fs::remove_file(mark());
    }
}

pub fn start(on: bool, card: &str) -> Result<(), PlatformError> {
    *lock(&STARTED) = (on, card.to_string());
    if on {
        let tried = if mark().exists() {
            Err("it failed last time".into())
        } else {
            try_card(card)
        };
        match tried {
            Ok(()) => {
                ON.store(true, Ordering::Relaxed);
                return Ok(());
            }
            Err(e) => {
                FAILED.store(true, Ordering::Relaxed);
                crate::log::warn(
                    "app",
                    format!("the processor draws the window, not a graphics card: {e}"),
                );
            }
        }
    }
    BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()
}

fn try_card(card: &str) -> Result<(), PlatformError> {
    // Many Linux machines, virtual ones above all, have no card that can draw the window.
    if cfg!(target_os = "linux") && adapters().iter().all(|c| c.device_type == wgpu::DeviceType::Cpu) {
        return Err("no graphics card with Vulkan was found".into());
    }
    set_mark();
    let mut settings = WGPUSettings::default();
    settings.backends = API;
    settings.power_preference = preference(card);
    // The one in Windows, so a copy that other software put on PATH is never loaded.
    settings.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
    // The defaults reserve far more memory than this window uses.
    settings.device_required_limits.max_non_sampler_bindings = 4096;
    settings.device_memory_hints = wgpu::MemoryHints::Manual {
        suballocated_device_memory_block_size: (4 << 20)..(8 << 20),
    };
    let result = BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("femtovg-wgpu".into())
        .require_wgpu_30(WGPUConfiguration::Automatic(settings))
        .select();
    let _ = fs::remove_file(mark());
    result
}

/// Low power puts integrated cards first and falls back to a dedicated one.
fn preference(card: &str) -> wgpu::PowerPreference {
    match card {
        "dedicated" => wgpu::PowerPreference::HighPerformance,
        _ => wgpu::PowerPreference::LowPower,
    }
}

/// Call before a window first shows: a crash before its first frame is out counts as a failed card.
pub fn watch(window: &slint::Window) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    set_mark();
    let mut first = true;
    let _ = window.set_rendering_notifier(move |state, api| match (state, api) {
        (RenderingState::RenderingSetup, GraphicsAPI::WGPU30 { device, .. }) => {
            crate::log::info(
                "app",
                format!("{} draws the window", device.adapter_info().name),
            );
            device.on_uncaptured_error(Arc::new(|e: wgpu::Error| lose(&e.to_string())));
            device.set_device_lost_callback(|reason, text| {
                // Closing a window destroys its device too.
                if reason != wgpu::DeviceLostReason::Destroyed {
                    lose(&text);
                }
            });
        }
        (RenderingState::AfterRendering, _) if first => {
            first = false;
            Timer::single_shot(Duration::ZERO, clear_mark);
        }
        _ => {}
    });
}

/// Ends the event loop, since the renderer would only leave a frozen window.
fn lose(why: &str) {
    if !LOST.swap(true, Ordering::Relaxed) {
        crate::log::error("app", format!("the graphics card stopped working: {why}"));
        let _ = slint::quit_event_loop();
    }
}

/// Runs the windows until FoxDen quits. True when the card failed, so a new copy should start.
pub fn run() -> bool {
    // After losing its device the renderer can panic before the loop ends.
    let ended = catch_unwind(AssertUnwindSafe(slint::run_event_loop_until_quit));
    if let Ok(Err(e)) = &ended {
        crate::log::error("app", format!("the window failed: {e}"));
    }
    let failed = matches!(ended, Ok(Err(_))) || LOST.load(Ordering::Relaxed) || mark().exists();
    if failed && ON.load(Ordering::Relaxed) {
        return true;
    }
    if let Err(panic) = ended {
        resume_unwind(panic);
    }
    false
}

/// The setting's value and the name of each card, read once. Never touches the drivers while the processor draws.
pub fn cards() -> &'static [(&'static str, String)] {
    static CARDS: OnceLock<Vec<(&'static str, String)>> = OnceLock::new();
    CARDS.get_or_init(|| {
        if ON.load(Ordering::Relaxed) {
            find_cards()
        } else if failed() {
            vec![
                ("integrated", "Integrated".into()),
                ("dedicated", "Dedicated".into()),
            ]
        } else {
            Vec::new()
        }
    })
}

fn adapters() -> Vec<wgpu::AdapterInfo> {
    let mut wanted = wgpu::InstanceDescriptor::new_without_display_handle();
    wanted.backends = API;
    let instance = wgpu::Instance::new(wanted);
    let found = pin!(instance.enumerate_adapters(API));
    let Poll::Ready(found) = found.poll(&mut Context::from_waker(Waker::noop())) else {
        return Vec::new();
    };
    found.iter().map(|a| a.get_info()).collect()
}

/// The setting picks a kind of card, so each kind is listed once.
fn find_cards() -> Vec<(&'static str, String)> {
    let found = adapters();
    [
        ("integrated", wgpu::DeviceType::IntegratedGpu),
        ("dedicated", wgpu::DeviceType::DiscreteGpu),
    ]
    .into_iter()
    .filter_map(|(kind, is)| {
        Some((
            kind,
            found
                .iter()
                .find(|c| c.device_type == is)?
                .name
                .replace("(R)", "")
                .replace("(TM)", ""),
        ))
    })
    .collect()
}

pub fn failed() -> bool {
    FAILED.load(Ordering::Relaxed)
}

/// Whether these settings differ from the ones this copy started with.
pub fn changed(on: bool, card: &str) -> bool {
    let started = lock(&STARTED);
    on != started.0 || (on && card != started.1)
}

/// Starts a new copy that tries the card again. The caller quits this one.
pub fn restart() -> std::io::Result<()> {
    let _ = fs::remove_file(mark());
    launch(&[RESTARTED])
}

/// The card stopped working: a new copy tries it once more, and one after that uses the processor.
pub fn restart_after_failure() {
    if std::env::args().any(|arg| arg == AFTER_FAILURE) {
        set_mark();
    }
    if let Err(e) = launch(&[RESTARTED, AFTER_FAILURE]) {
        crate::log::error("app", format!("FoxDen could not start again: {e}"));
    }
}

fn launch(args: &[&str]) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    let program = crate::linux::program()?;
    #[cfg(windows)]
    let program = std::env::current_exe()?;
    Command::new(program)
        .args(args)
        .spawn()
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_dedicated_prefers_the_fast_card() {
        for card in ["auto", "integrated", "", "something else"] {
            assert_eq!(preference(card), wgpu::PowerPreference::LowPower);
        }
        assert_eq!(
            preference("dedicated"),
            wgpu::PowerPreference::HighPerformance
        );
    }

    #[test]
    fn the_card_only_matters_while_acceleration_is_on() {
        *lock(&STARTED) = (true, "auto".into());
        assert!(!changed(true, "auto"));
        assert!(changed(true, "dedicated") && changed(false, "auto"));
        *lock(&STARTED) = (false, "auto".into());
        assert!(!changed(false, "dedicated"));
    }
}
