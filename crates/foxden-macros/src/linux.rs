//! Playing, recording and hotkeys need every key press of the desktop, which FoxDen does not read on
//! Linux yet.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::{Hotkey, Library, Step};

const NOT_YET: &str = "FoxDen does not play or record macros on Linux yet";

pub struct Host(());

impl Host {
    pub fn new(_library: Arc<Mutex<Library>>) -> Self {
        Host(())
    }

    pub fn bindings_on(&self) -> bool {
        false
    }

    pub fn is_recording(&self) -> bool {
        false
    }

    pub fn is_catching(&self) -> bool {
        false
    }

    pub fn running(&self) -> Vec<String> {
        Vec::new()
    }

    pub fn refresh_bindings(&self) {}

    pub fn set_bindings(&self, on: bool) -> Result<(), String> {
        if on { Err(NOT_YET.into()) } else { Ok(()) }
    }

    pub fn start_recording(&self) -> Result<(), String> {
        Err(NOT_YET.into())
    }

    pub fn stop_recording(&self) -> Vec<Step> {
        Vec::new()
    }

    pub fn catch_hotkey(&self, _done: impl FnOnce(Option<Hotkey>) + Send + 'static) -> Result<(), String> {
        Err(NOT_YET.into())
    }

    pub fn cancel_catch(&self) {}

    pub fn play_now(&self, _id: &str, _delay: Duration) -> Result<(), String> {
        Err(NOT_YET.into())
    }

    pub fn stop(&self, _id: &str) {}

    pub fn stop_all(&self) {}
}
