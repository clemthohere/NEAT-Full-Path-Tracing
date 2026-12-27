// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//! Whether a persistent place shows what its record says ([`crate::render::whole`]).
use super::*;

/// What a look at a place found.
#[derive(Default)]
pub(crate) struct Look {
    /// What is wrong with it.
    pub(crate) wrong: Option<String>,
    /// It shows bytes in texels of 12 through a window that begins earlier than others: their address and number.
    pub(crate) texels: Option<(u64, u64)>,
    /// Its record is of a texture, and it shows nothing.
    pub(crate) nothing: bool,
}

impl Views {
    /// Looks at persistent place `place`, whose record is `w`. `held`: whether the byte at an address is one of a buffer's. (What a record says of
    /// memory that nobody holds is old, and says nothing.)
    pub(crate) fn look_at_place(&self, place: u32, w: &Words, held: &dyn Fn(u64) -> bool) -> Look {
        let mut look = Look::default();
        let Some(says) = records::read(&self.shapes, w) else { return look };
        let slot = self.of(place);
        let made = self.places.made_from(slot);
        if made != records::sum(w) {
            look.wrong = Some(if made == 0 { "nothing was made for the record that is there" } else { "its view was made from another record" }.into());
            return look;
        }
        let buffer = |words: &[u32; 10], unordered: bool, memory: u64| decode::buffer(words, unordered, memory).ok();
        let view = match &says {
            Says::Constant { address, size } => {
                look.wrong = self.constants_amiss(slot, self.space.title_address(*address), u64::from(*size), held);
                None
            }
            Says::Shader { resource, desc } | Says::Unordered { resource, desc } => {
                let unordered = matches!(says, Says::Unordered { .. });
                match resource.what() {
                    Some(What::Buffer { address, bytes }) => buffer(&desc.unwrap_or_else(|| whole_buffer(bytes, unordered)), unordered, address),
                    Some(What::Texture { .. }) => {
                        look.nothing = self.stands_in[slot as usize].load(Acquire) == 0;
                        None
                    }
                    None => None,
                }
            }
            Says::Placed { unordered, resource, desc } if resource[0] == D3D12_RESOURCE_DIMENSION_BUFFER.0 as u32 => {
                let address = self.space.title_address(u64::from(desc[10]) | u64::from(desc[11]) << 32);
                buffer(&desc[..10].try_into().expect("ten"), *unordered, address)
            }
            Says::Placed { .. } => {
                look.nothing = self.stands_in[slot as usize].load(Acquire) == 0;
                None
            }
        };
        if let Some(v) = view
            && held(v.address + u64::from(v.shift))
        {
            look.wrong = self.buffer_amiss(slot, &v);
            let texels = matches!(v.form, Form::Typed { texel: 12, .. });
            if texels && look.wrong.is_none() && self.space.place(v.address).is_some_and(|(_, at)| at % 12 != 0) {
                look.texels = Some((v.address, v.own_bytes()));
            }
        }
        if look.wrong.is_none() {
            let words = u64::from(self.word(slot, false)) | u64::from(self.word(slot, true)) << 32;
            let told = self.told[place as usize].load(Relaxed);
            if told != words {
                look.wrong = Some(format!("tables name it by {told:#x}, and its view by {words:#x}"));
            }
        }
        if let Some(wrong) = &mut look.wrong
            && slot != place
        {
            wrong.push_str(&format!(" (it borrows place {slot})"));
        }
        look
    }

    fn buffer_amiss(&self, slot: u32, v: &BufferView) -> Option<String> {
        let (len, shown) = (v.own_bytes(), u64::from(self.len_of[slot as usize].load(Relaxed) & !UNORDERED));
        let (va, must) = (self.va_of[slot as usize].load(Relaxed), self.space.va(v.address) + u64::from(v.shift));
        if va != must {
            return Some(format!("it shows the card's address {va:#x}, and its {len} bytes at {:#x} are at {must:#x}: {v:?}", v.address));
        }
        if !self.space.backed(v.address, len) {
            return Some(format!("no memory of the card's stands behind all of its {len} bytes at {:#x}: {v:?}", v.address));
        }
        (shown < len).then(|| format!("it shows {shown} of its {len} bytes at {:#x}: {v:?}", v.address))
    }

    fn constants_amiss(&self, slot: u32, address: u64, size: u64, held: &dyn Fn(u64) -> bool) -> Option<String> {
        if address == 0 || size == 0 || address % 16 != 0 || !(held(address) || self.space.in_arena(address)) {
            return None;
        }
        let (va, must) = (self.va_of[slot as usize].load(Relaxed), self.space.va(address));
        if va.wrapping_sub(self.copies_at.0) < COPIES {
            // (Constants in the title's own memory are copied for their slot.)
            return None;
        }
        if va != must {
            return Some(format!("it shows constants at the card's address {va:#x}, and its {size} bytes at {address:#x} are at {must:#x}"));
        }
        if !self.space.backed(address, size) {
            return Some(format!("no memory of the card's stands behind all of its {size} bytes of constants at {address:#x}"));
        }
        let (short, must) = (self.short_of[slot as usize].load(Relaxed), self.space.known_short(address, size).map_or(0, short_word));
        (short != must).then(|| format!("programs know its {size} bytes of constants at {address:#x} by the word {short:#x}, and that is {must:#x}"))
    }
}
