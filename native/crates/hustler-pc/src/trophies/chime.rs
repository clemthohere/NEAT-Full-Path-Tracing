// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! The sound when a trophy is got: a few notes of a small bell, worked out here and played by Windows. For a golden one there are more of them.
use std::sync::OnceLock;

use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

const RATE: u32 = 48_000;
/// Seconds after the beginning, tones a second, how loud.
type Note = (f32, f32, f32);
const USUAL: [Note; 3] = [(0.0, 659.26, 0.8), (0.11, 987.77, 0.9), (0.22, 1318.51, 1.0)];
const GOLDEN: [Note; 6] = [(0.0, 659.26, 0.8), (0.1, 830.61, 0.8), (0.2, 987.77, 0.9), (0.3, 1318.51, 1.0), (0.52, 987.77, 0.5), (0.62, 1661.22, 0.9)];
/// How long the last note rings.
const RINGS: f32 = 1.3;
/// What a bell's tone is made of: how much higher, how loud, how fast it dies away.
const PARTS: [(f32, f32, f32); 4] = [(1.0, 1.0, 3.5), (2.0, 0.35, 5.5), (3.01, 0.16, 8.0), (5.4, 0.07, 14.0)];

/// How loud the player wants it, of all there is: `LARP_TROPHY_SOUND=off|low|normal|high`.
fn volume(wanted: Option<&str>) -> f32 {
    match wanted.map(|w| w.trim().to_ascii_lowercase()).as_deref() {
        Some("off" | "0") => 0.0,
        Some("low") => 0.12,
        Some("high") => 0.6,
        _ => 0.3,
    }
}

/// The notes as a file of Windows' own kind: one channel, 16 bits.
fn wave(notes: &[Note], volume: f32) -> Vec<u8> {
    let seconds = notes.iter().map(|n| n.0).fold(0.0, f32::max) + RINGS;
    let sound: Vec<f32> = (0..(seconds * RATE as f32) as u32)
        .map(|i| {
            let now = i as f32 / RATE as f32;
            let note = |&(from, tone, loud): &Note| {
                let t = now - from;
                if t < 0.0 {
                    return 0.0;
                }
                let part = |&(higher, loud, dies): &(f32, f32, f32)| loud * (-dies * t).exp() * (std::f32::consts::TAU * tone * higher * t).sin();
                // (Neither the beginning nor the end is a jump.)
                loud * (t / 0.004).min(1.0) * PARTS.iter().map(part).sum::<f32>()
            };
            notes.iter().map(note).sum::<f32>() * ((seconds - now) / 0.08).min(1.0)
        })
        .collect();
    let most = sound.iter().fold(f32::MIN_POSITIVE, |most, s| most.max(s.abs()));
    let bytes = 2 * sound.len() as u32;
    let mut file = Vec::with_capacity(44 + bytes as usize);
    file.extend(b"RIFF");
    file.extend((36 + bytes).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend([1u16, 1].map(u16::to_le_bytes).concat());
    file.extend([RATE, 2 * RATE].map(u32::to_le_bytes).concat());
    file.extend([2u16, 16].map(u16::to_le_bytes).concat());
    file.extend(b"data");
    file.extend(bytes.to_le_bytes());
    file.extend(sound.iter().flat_map(|s| ((s / most * volume * f32::from(i16::MAX)) as i16).to_le_bytes()));
    file
}

/// Plays it, beside whatever the game plays, and does not wait for its end.
pub(super) fn play(golden: bool) {
    static VOLUME: OnceLock<f32> = OnceLock::new();
    static WAVES: [OnceLock<Vec<u8>>; 2] = [const { OnceLock::new() }; 2];
    let volume = *VOLUME.get_or_init(|| volume(std::env::var("LARP_TROPHY_SOUND").ok().as_deref()));
    if volume <= 0.0 {
        return;
    }
    let wave = WAVES[usize::from(golden)].get_or_init(|| wave(if golden { &GOLDEN } else { &USUAL }, volume));
    // SAFETY: a whole file, which stays where it is as long as the process lives.
    if unsafe { PlaySoundW(wave.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) } == 0 {
        tracing::debug!("trophies: Windows does not play the sound");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_as_loud_as_the_player_wants_and_ends_in_silence() {
        assert_eq!([None, Some("off"), Some("Low "), Some("normal"), Some("high"), Some("?")].map(volume), [0.3, 0.0, 0.12, 0.3, 0.6, 0.3]);
        for notes in [&USUAL[..], &GOLDEN] {
            let file = wave(notes, 0.3);
            let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
            assert_eq!((word(4) + 8, word(40) + 44, word(24)), (file.len(), file.len(), 48_000));
            let sound: Vec<i16> = file[44..].chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect();
            let most = sound.iter().map(|s| s.unsigned_abs()).max().unwrap();
            assert!((9820..=9831).contains(&most), "{most}");
            assert!(sound[0] == 0 && sound.last().unwrap().abs() < 10);
        }
    }
}
