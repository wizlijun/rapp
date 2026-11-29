//! The Windows host (spec §5.3).
//!
//! Portable tables, geometry, compositing, scaling, scroll and clipboard mapping live at the
//! crate root and compile/test on every OS. All platform gating, Win32 / DXGI / D3D11 / WinRT
//! system calls, and `unsafe` code live strictly under `src/win/`.

pub mod appid;
pub mod classify;
pub mod cliptypes;
pub mod compose;
pub mod helper;
pub mod ids;
pub mod keymap;
pub mod launchplan;
pub mod roles;
pub mod scale;
pub mod scrollmap;
pub mod win;
