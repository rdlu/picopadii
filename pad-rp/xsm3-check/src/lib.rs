//! The firmware's XSM3 modules that need no hardware, for the host test
//! with the real xsm3 crate (`Cargo.toml`).
#![allow(dead_code, reason = "the test uses a part of the modules")]

#[path = "../../src/xsm3/exchange.rs"]
pub mod exchange;
#[path = "../../src/xsm3/material.rs"]
pub mod material;
