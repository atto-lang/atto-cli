//! Bounded artifact header classification. Not full format validation, ABI proof, or authorization.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Family {
    Elf64X86,
    Elf64Arm,
    Elf32X86,
    Elf32Arm,
    WasmV1,
}

const LIMIT: usize = 64 * 1024 * 1024;

/// Only ELF little-endian relocatable objects with ordinary bounded section tables,
/// or the Wasm v1 container magic/version. ARM variants and Wasm linking/runtime
/// properties cannot be distinguished by this gate.
pub fn classify(bytes: &[u8]) -> Option<Family> {
    if bytes.len() > LIMIT {
        return None;
    }
    if bytes.starts_with(b"\0asm") {
        return (bytes.get(4..8) == Some(&[1, 0, 0, 0][..])).then_some(Family::WasmV1);
    }
    if bytes.get(..4) != Some(b"\x7fELF") || bytes.len() < 16 || bytes[5] != 1 || bytes[6] != 1 {
        return None;
    }
    let (header, sh_size, off_at, size_at, count_at) = match bytes[4] {
        1 => (52, 40, 32, 46, 48),
        2 => (64, 64, 40, 58, 60),
        _ => return None,
    };
    if bytes.len() < header {
        return None;
    }
    let u16_at = |n| u16::from_le_bytes([bytes[n], bytes[n + 1]]);
    if u16_at(16) != 1
        || bytes[20..24] != [1, 0, 0, 0]
        || usize::from(u16_at(size_at - 6)) != header
        || usize::from(u16_at(size_at)) != sh_size
    {
        return None;
    }
    let offset = if header == 52 {
        u64::from(u32::from_le_bytes(
            bytes[off_at..off_at + 4].try_into().ok()?,
        ))
    } else {
        u64::from_le_bytes(bytes[off_at..off_at + 8].try_into().ok()?)
    };
    let count = u64::from(u16_at(count_at));
    if count == 0
        || offset < header as u64
        || offset.checked_add(count.checked_mul(sh_size as u64)?)? > bytes.len() as u64
    {
        return None;
    }
    match (bytes[4], u16_at(18)) {
        (1, 3) => Some(Family::Elf32X86),
        (1, 40) => Some(Family::Elf32Arm),
        (2, 62) => Some(Family::Elf64X86),
        (2, 183) => Some(Family::Elf64Arm),
        _ => None,
    }
}

/// Coarse family expectation only: never claim exact ARM subtype, OS, calling ABI,
/// full AOT or executable validity from matching a header.
pub fn expected_family(triple: &str) -> Option<Family> {
    match triple {
        "x86_64-unknown-linux-gnu" => Some(Family::Elf64X86),
        "aarch64-unknown-linux-gnu" => Some(Family::Elf64Arm),
        "i686-unknown-linux-gnu" => Some(Family::Elf32X86),
        "armv7-unknown-linux-gnueabihf" | "thumbv7m-none-eabi" => Some(Family::Elf32Arm),
        "wasm32-unknown-unknown" => Some(Family::WasmV1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn elf(class: u8, machine: u16) -> Vec<u8> {
        let (h, s, o, z, n) = if class == 1 {
            (52usize, 40usize, 32, 46, 48)
        } else {
            (64, 64, 40, 58, 60)
        };
        let mut b = vec![0u8; h + s];
        b[..4].copy_from_slice(b"\x7fELF");
        b[4] = class;
        b[5] = 1;
        b[6] = 1;
        b[16] = 1;
        b[18..20].copy_from_slice(&machine.to_le_bytes());
        b[20] = 1;
        b[o..o + 4].copy_from_slice(&(h as u32).to_le_bytes());
        b[z - 6..z - 4].copy_from_slice(&(h as u16).to_le_bytes());
        b[z..z + 2].copy_from_slice(&(s as u16).to_le_bytes());
        b[n] = 1;
        b
    }
    #[test]
    fn families_and_truncation() {
        for (class, machine, family) in [
            (1, 3, Family::Elf32X86),
            (1, 40, Family::Elf32Arm),
            (2, 62, Family::Elf64X86),
            (2, 183, Family::Elf64Arm),
        ] {
            let b = elf(class, machine);
            assert_eq!(classify(&b), Some(family));
            for n in 0..b.len() {
                assert_eq!(classify(&b[..n]), None);
            }
            let mut bad = b.clone();
            bad[5] = 2;
            assert_eq!(classify(&bad), None);
            let mut bad = b.clone();
            bad[16] = 2;
            assert_eq!(classify(&bad), None);
            let mut bad = b.clone();
            bad[18] = 255;
            bad[19] = 255;
            assert_eq!(classify(&bad), None);
        }
        assert_eq!(classify(b"\0asm\x01\0\0\0"), Some(Family::WasmV1));
        assert_eq!(classify(b"\0asm\x02\0\0\0"), None);
        assert_eq!(expected_family("host"), None);
        assert_eq!(
            expected_family("armv7-unknown-linux-gnueabihf"),
            expected_family("thumbv7m-none-eabi")
        );
    }
}
