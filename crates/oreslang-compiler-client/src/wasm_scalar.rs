//! Narrow linked scalar Wasm grammar, not a general validator or execution authorization.
const LIMIT: usize = 65536;
const HEADER: &[u8] = b"\0asm\x01\0\0\0";

fn u32_leb(b: &[u8], p: &mut usize) -> Option<usize> {
    let mut v = 0u64;
    for i in 0..5 {
        let x = *b.get(*p)?;
        *p += 1;
        v |= u64::from(x & 127) << (7 * i);
        if x & 128 == 0 {
            if v > u64::from(u32::MAX) || (i > 0 && x & 127 == 0) {
                return None;
            }
            return usize::try_from(v).ok();
        }
    }
    None
}

fn signed(b: &[u8], bits: u32) -> Option<i64> {
    let mut v = 0i128;
    let max_len = ((bits + 6) / 7) as usize;
    for (i, &x) in b.iter().take(max_len).enumerate() {
        let shift = 7 * i;
        v |= i128::from(x & 127) << shift;
        if x & 128 == 0 {
            if i + 1 != b.len() {
                return None;
            }
            if x & 64 != 0 {
                v -= 1i128 << (shift + 7);
            }
            let bound = 1i128 << (bits - 1);
            if v < -bound || v >= bound {
                return None;
            }
            if i > 0 && ((x == 0 && b[i - 1] & 64 == 0) || (x == 127 && b[i - 1] & 64 != 0)) {
                return None;
            }
            return i64::try_from(v).ok();
        }
    }
    None
}

/// Exactly one constant-returning i64 function, two fixed pages and two exports.
/// Optional inert table/global permit a stripped Clang fixture. The result is
/// structural evidence only; independent engine validation is not performed here.
pub fn inspect_scalar_wasm(b: &[u8]) -> Option<i64> {
    if b.len() > LIMIT || !b.starts_with(HEADER) {
        return None;
    }
    let mut sections: [Option<&[u8]>; 11] = [None; 11];
    let (mut p, mut last) = (8usize, 0u8);
    while p < b.len() {
        let id = *b.get(p)?;
        p += 1;
        if !matches!(id, 1 | 3 | 4 | 5 | 6 | 7 | 10) || id <= last {
            return None;
        }
        last = id;
        let n = u32_leb(b, &mut p)?;
        let end = p.checked_add(n)?;
        sections[usize::from(id)] = Some(b.get(p..end)?);
        p = end;
    }
    if sections[1]? != [1, 96, 0, 1, 126] || sections[3]? != [1, 0] || sections[5]? != [1, 1, 2, 2]
    {
        return None;
    }
    if let Some(t) = sections[4] {
        if t != [1, 112, 1, 1, 1] {
            return None;
        }
    }
    if let Some(g) = sections[6] {
        if g.len() < 6 || !g.starts_with(&[1, 127, 1, 65]) || g.last() != Some(&11) {
            return None;
        }
        signed(&g[4..g.len() - 1], 32)?;
    }
    let exports = sections[7]?;
    if exports
        != [
            2, 6, 109, 101, 109, 111, 114, 121, 2, 0, 4, 109, 97, 105, 110, 0, 0,
        ]
        && exports
            != [
                2, 4, 109, 97, 105, 110, 0, 0, 6, 109, 101, 109, 111, 114, 121, 2, 0,
            ]
    {
        return None;
    }
    let code = sections[10]?;
    if code.first() != Some(&1) {
        return None;
    }
    let mut start = 1;
    let len = u32_leb(code, &mut start)?;
    let body = code.get(start..)?;
    if body.len() != len || len < 4 || !body.starts_with(&[0, 66]) || body.last() != Some(&11) {
        return None;
    }
    signed(&body[2..len - 1], 64)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(v: &[u8]) -> Vec<u8> {
        let mut b = vec![
            0,
            97,
            115,
            109,
            1,
            0,
            0,
            0,
            1,
            5,
            1,
            96,
            0,
            1,
            126,
            3,
            2,
            1,
            0,
            5,
            4,
            1,
            1,
            2,
            2,
            7,
            17,
            2,
            6,
            109,
            101,
            109,
            111,
            114,
            121,
            2,
            0,
            4,
            109,
            97,
            105,
            110,
            0,
            0,
            10,
            (v.len() + 5) as u8,
            1,
            (v.len() + 3) as u8,
            0,
            66,
        ];
        b.extend_from_slice(v);
        b.push(11);
        b
    }
    #[test]
    fn scalar_and_all_truncations() {
        let b = fixture(&[42]);
        assert_eq!(inspect_scalar_wasm(&b), Some(42));
        for n in 0..b.len() {
            assert_eq!(inspect_scalar_wasm(&b[..n]), None);
        }
        assert_eq!(inspect_scalar_wasm(&fixture(&[127])), Some(-1));
        let mut b = b;
        b[24] = 3;
        assert_eq!(inspect_scalar_wasm(&b), None);
    }
    #[test]
    fn exhaustive_short_signed_encodings() {
        let mut accepted = 0;
        for a in 0u8..=255 {
            let one = if a < 128 {
                Some(if a < 64 {
                    i64::from(a)
                } else {
                    i64::from(a) - 128
                })
            } else {
                None
            };
            assert_eq!(inspect_scalar_wasm(&fixture(&[a])), one);
            accepted += usize::from(one.is_some());
            for b in 0u8..=255 {
                let n = i64::from(a & 127)
                    + 128
                        * if b < 64 {
                            i64::from(b)
                        } else {
                            i64::from(b) - 128
                        };
                let two = if a >= 128 && b < 128 && !(-64..=63).contains(&n) {
                    Some(n)
                } else {
                    None
                };
                assert_eq!(inspect_scalar_wasm(&fixture(&[a, b])), two);
                accepted += usize::from(two.is_some());
            }
        }
        assert_eq!(accepted, 16384);
    }
}
