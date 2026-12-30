// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared mqhaji RenoDX.4 controls and the Native display adapter.
//! Ported from recompdev/tequila v1.0.0 (`a579ef1`, adapted from mqhaji/larp-more-better v0.8.1-renodx.4).
include!("../../../shaders/reno4/control.rs");

fn display_gamut() -> Option<[f32; 9]> {
    crate::render::hdr::gamut()
}
