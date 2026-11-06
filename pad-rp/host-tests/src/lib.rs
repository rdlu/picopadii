//! The pure modules of the firmware, compiled for the host: the same
//! files as in `pad-rp/src`, so the tests in `tests/` check what the
//! firmware builds. They have no hardware types; the rest of `pad-rp`
//! (embassy, the PAC) builds only for the thumb targets.

#![no_std]

#[path = "../../src/board.rs"]
pub mod board;
#[path = "../../src/build_info.rs"]
pub mod build_info;
#[path = "../../src/channel/mod.rs"]
pub mod channel;
#[path = "../../src/config.rs"]
pub mod config;
#[path = "../../src/front.rs"]
pub mod front;
#[path = "../../src/game_view.rs"]
pub mod game_view;
#[path = "../../src/handoff.rs"]
pub mod handoff;
#[path = "../../src/host_record.rs"]
pub mod host_record;
#[path = "../../src/image_sector.rs"]
pub mod image_sector;
#[path = "../../src/layer.rs"]
pub mod layer;
#[path = "../../src/lights_input.rs"]
pub mod lights_input;
#[path = "../../src/menu.rs"]
pub mod menu;
#[path = "../../src/mode.rs"]
pub mod mode;
#[path = "../../src/profile.rs"]
pub mod profile;
#[path = "../../src/stall.rs"]
pub mod stall;
#[path = "../../src/sticks.rs"]
pub mod sticks;
#[path = "../../src/suspend.rs"]
pub mod suspend;
#[path = "../../src/wake.rs"]
pub mod wake;
/// The XSM3 exchange on EP0 (the `xsm3` feature's; it needs no xsm3
/// crate, so the tests include it in every build).
#[path = "../../src/xsm3/exchange.rs"]
pub mod xsm3_exchange;
#[path = "../../src/zen.rs"]
pub mod zen;
