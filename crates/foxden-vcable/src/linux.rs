//! VB-CABLE does not exist on Linux, so nothing is found and nothing is set.

use crate::{Endpoint, Result, Status};

pub fn com_init() {}

pub fn status() -> Status {
    Status::default()
}

pub fn endpoints() -> Result<Vec<Endpoint>> {
    Ok(Vec::new())
}

pub fn driver_present() -> bool {
    false
}

pub fn ours() -> bool {
    false
}

pub fn set_default(_id: &str) -> Result<()> {
    Err("FoxDen does not set the default device on Linux yet".into())
}
