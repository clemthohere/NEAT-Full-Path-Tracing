//! What is compiled before play besides the engine's pipelines ([`super::prepare`]): programs of ours that take the driver, or Windows' compiler, long.
//!
//! They were made when they were first wanted. With a new build path traced light then came more than a minute after it was turned on, and once more after the
//! picture got larger. Nothing of them is kept by us: the driver has them in its own file, and from there all of them are there within three seconds. So
//! making them once, in a program from the same place, is all there is to do, as long as nobody deletes that file ([`super::prepare`]).
use windows::Win32::Graphics::Direct3D12::ID3D12Device;

use super::compiled::Name;
use super::paths::{Size, passes};
use super::{card, rrdecode, rrmask};

/// One of them.
pub(in crate::render) struct Ours {
    /// For the log.
    pub what: String,
    /// Of all that the driver is given for it.
    pub name: Name,
    /// What it costs, in milliseconds of a thread, as [`Pipelines::work`](super::pipelines::Pipelines::work) counts.
    pub work: u32,
    /// Something of it that is not the driver's is missing, too.
    pub lacks: bool,
    /// Has it made, as in play, and lets go of it.
    pub make: Box<dyn Fn() -> Result<(), String> + Send + Sync>,
}

/// All of them for this card.
pub(super) fn all(device: &ID3D12Device) -> Vec<Ours> {
    if !card::is_nvidias() {
        return Vec::new();
    }
    let mut all = Vec::new();
    for size in [Size::Usual, Size::Large] {
        match passes::ahead(device, size) {
            Ok(some) => all.extend(some),
            Err(why) => tracing::warn!(?size, why, "path tracing: its programs are not compiled before play"),
        }
    }
    all.extend(rrdecode::ahead());
    all.extend(rrmask::ahead());
    each_once(all)
}

/// (Some of the light's programs are the same for both sizes.)
fn each_once(mut all: Vec<Ours>) -> Vec<Ours> {
    let mut seen = std::collections::HashSet::new();
    all.retain(|one| seen.insert(one.name));
    all
}
