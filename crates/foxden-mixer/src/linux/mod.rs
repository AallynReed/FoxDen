//! Linux: which apps run and what is plugged in. Sound itself is not here yet, so there are no
//! outputs, inputs or volumes.

pub mod router;
pub mod system;
pub mod volumes;

const NOT_YET: &str = "FoxDen does not handle sound on Linux yet";
