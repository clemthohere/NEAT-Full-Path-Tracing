//! Card-specific shader/pipeline safety guards.
//!
//! Breaking-glass pass (`0xaad44729dfb5ab59`): on NVIDIA RTX 50 (Blackwell) cards it hangs the device (`0x887A0006`)
//! when a car crashes or a window shatters. Adapted from ka1qux (`clancy-larp` commit `905af51`, GPL-3.0-or-later)
//! and Suspect Native (`#151`/`#158`, GPL-3.0-or-later) via Tequila v1.1.0 (`render/guard.rs`, commit `c925f15`, GPL-3.0-or-later).
//! `LARP_BROKEN_GLASS=1` draws it anyway; `LARP_BROKEN_GLASS=0` skips it on all cards.
use std::sync::OnceLock;

/// Breaking-glass pass hash that triggers TDR (`DXGI_ERROR_DEVICE_HUNG`, `0x887A0006`) on NVIDIA RTX 50 cards.
const BROKEN_GLASS: u64 = 0xaad4_4729_dfb5_ab59;

/// What `LARP_BROKEN_GLASS` asks for: `0` leaves [`BROKEN_GLASS`] out on any card, `1` draws it on all; otherwise RTX 50 cards skip it.
fn glass_whole(asked: Option<&str>, blackwell: bool) -> bool {
    match asked.map(str::trim) {
        Some("0") => true,
        Some("1") => false,
        _ => blackwell,
    }
}

/// Whether [`BROKEN_GLASS`] is left out on this card (`LARP_BROKEN_GLASS`).
pub(super) fn glass_stays_whole() -> bool {
    static OUT: OnceLock<bool> = OnceLock::new();
    *OUT.get_or_init(|| glass_whole(std::env::var("LARP_BROKEN_GLASS").ok().as_deref(), super::card::is_blackwell()))
}

/// Why a pipeline of these programs is not made on this card.
pub(super) fn leaves_out(programs: impl Iterator<Item = u64>) -> Option<&'static str> {
    let mut has_broken_glass = false;
    for hash in programs {
        has_broken_glass |= hash == BROKEN_GLASS;
    }
    if has_broken_glass && glass_stays_whole() {
        return Some("RTX 50 cards hang in the breaking-glass pass (LARP_BROKEN_GLASS=1 draws it anyway)");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtx_50_cards_skip_broken_glass_unless_overridden() {
        assert_eq!(
            [None, Some("0"), Some("1 "), Some("x")].map(|asked| [glass_whole(asked, true), glass_whole(asked, false)]),
            [[true, false], [true; 2], [false; 2], [true, false]]
        );
        assert!(leaves_out([1, 2].into_iter()).is_none());
    }
}
