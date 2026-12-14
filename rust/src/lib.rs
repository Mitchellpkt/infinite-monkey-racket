//! Cross-platform, reproducible Hamlet monkey experiment.
//!
//! The text is split into independent windows. Window `i` uses seed
//! `starting_seed + i` and its characters depend on nothing else, so any window
//! can be regenerated from its seed alone and the result is identical on every
//! platform.

pub mod rng;
pub mod run;
pub mod scanner;
pub mod verify;
pub mod window;
