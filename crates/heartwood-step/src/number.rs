//! Numbers to text and back. Reals survive the round trip bit for bit.

use std::io::Write;

const POW10: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// Reads a real or an integer at `pos`. Returns the value and the offset just
/// behind it, or `None` when there is no number or it is too large.
#[inline]
pub fn parse_real(text: &[u8], pos: usize) -> Option<(f64, usize)> {
    let mut i = pos;
    let digit = |i: usize| match text.get(i) {
        Some(b) if b.is_ascii_digit() => Some((b - b'0') as u64),
        _ => None,
    };
    let neg = match text.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let (mut m, first) = (0u64, i);
    while let Some(d) = digit(i) {
        m = m.wrapping_mul(10).wrapping_add(d);
        i += 1;
    }
    let mut digits = i - first;
    let mut exp = 0i64;
    if text.get(i) == Some(&b'.') {
        i += 1;
        let from = i;
        while let Some(d) = digit(i) {
            m = m.wrapping_mul(10).wrapping_add(d);
            i += 1;
        }
        exp = -((i - from) as i64);
        digits += i - from;
    }
    if digits == 0 {
        return None;
    }
    if let Some(b'E' | b'e') = text.get(i) {
        let mut j = i + 1;
        let minus = text.get(j) == Some(&b'-');
        if let Some(b'-' | b'+') = text.get(j) {
            j += 1;
        }
        if digit(j).is_some() {
            let mut e = 0i64;
            while let Some(d) = digit(j) {
                e = (e * 10 + d as i64).min(100_000);
                j += 1;
            }
            exp += if minus { -e } else { e };
            i = j;
        }
    }
    // A mantissa and a power of ten that are both exact need one correctly
    // rounded operation, which gives the closest number.
    let v = if digits <= 19 && m <= 1 << 53 && (-22..=22).contains(&exp) {
        let v = m as f64;
        let v = if exp < 0 {
            v / POW10[-exp as usize]
        } else {
            v * POW10[exp as usize]
        };
        if neg { -v } else { v }
    } else {
        std::str::from_utf8(&text[pos..i]).ok()?.parse().ok()?
    };
    v.is_finite().then_some((v, i))
}

pub fn write_int(buf: &mut Vec<u8>, mut n: u64) {
    let mut tmp = [0u8; 20];
    let mut i = tmp.len();
    loop {
        i -= 1;
        tmp[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    buf.extend_from_slice(&tmp[i..]);
}

/// Writes the shortest decimal that reads back as `x`, with the point that a
/// STEP real must have. `x` must be finite.
pub fn write_real(buf: &mut Vec<u8>, x: f64) {
    if x == 0.0 {
        buf.extend_from_slice(b"0.");
        return;
    }
    let a = x.abs();
    if a < 9e9 {
        // Most sizes in a drawing have at most six decimals.
        let r = (a * 1e6).round_ties_even();
        if r / 1e6 == a {
            if x < 0.0 {
                buf.push(b'-');
            }
            let r = r as u64;
            write_int(buf, r / 1_000_000);
            buf.push(b'.');
            let mut f = r % 1_000_000;
            let mut unit = 100_000;
            while f > 0 {
                buf.push(b'0' + (f / unit) as u8);
                f %= unit;
                unit /= 10;
            }
            return;
        }
    }
    let from = buf.len();
    if (1e-3..1e15).contains(&a) {
        let _ = write!(buf, "{x}");
        if !buf[from..].contains(&b'.') {
            buf.push(b'.');
        }
    } else {
        let _ = write!(buf, "{x:E}");
        if !buf[from..].contains(&b'.') {
            let e = from + buf[from..].iter().position(|&b| b == b'E').unwrap_or(0);
            buf.insert(e, b'.');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reals_survive_the_round_trip() {
        let mut xs = vec![
            0.0,
            1.0,
            -1.0,
            0.1,
            25.4,
            1e-7,
            1e300,
            -1e-300,
            5e-324,
            1e15,
            1e22,
            1.0 / 3.0,
        ];
        xs.extend([
            f64::MAX,
            f64::MIN_POSITIVE,
            123456789.123456,
            8999999999.999999,
            0.000001,
            1.5e-6,
        ]);
        let mut s = 0x9e3779b97f4a7c15u64;
        for _ in 0..20000 {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let x = f64::from_bits(s);
            if x.is_finite() {
                xs.push(x);
            }
            xs.push((s >> 40) as f64 / 1000.0);
            xs.push((s >> 11) as f64 / (1u64 << 45) as f64);
        }
        for x in xs {
            let mut b = Vec::new();
            write_real(&mut b, x);
            let text = String::from_utf8(b.clone()).unwrap();
            assert!(text.contains('.'), "{text}");
            assert_eq!(parse_real(&b, 0), Some((x, b.len())), "{text}");
        }
    }

    #[test]
    fn odd_ways_to_write_a_number() {
        let p = |s: &str| parse_real(s.as_bytes(), 0);
        assert_eq!(p("1.E-05,"), Some((1e-5, 6)));
        assert_eq!(p("+3"), Some((3.0, 2)));
        assert_eq!(p("-.5)"), Some((-0.5, 3)));
        assert_eq!(
            p("12345678901234567890123.4"),
            Some((12345678901234567890123.4, 25))
        );
        assert_eq!(p("1.E"), Some((1.0, 2)));
        assert_eq!(p("1.E999"), None);
        assert_eq!(p("."), None);
        assert_eq!(p("-"), None);
        assert_eq!(p(""), None);
    }
}
