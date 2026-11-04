//! A stand-in for the `xsm3` crate: see `Cargo.toml`. A build with the
//! `xsm3` feature and without the real crate stops here.

#![no_std]

compile_error!(
    "the xsm3 feature needs the xsm3 crate: build with `mise run uf2:xsm3` (it needs the xsm3 checkout next to this \
     repository, or XSM3_CRATE)"
);
