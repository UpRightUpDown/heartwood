//! Numbers, letters and strings, one after the other, from the text or the
//! binary form of a file.

use crate::error::{ErrorKind, Place, Result, XtError};

/// The binary form has this number where a value is missing. The text has a
/// question mark.
pub const NULL: f64 = -3.14158e13;

pub struct Scan<'a> {
    all: &'a [u8],
    pub pos: usize,
    pub binary: bool,
}

impl<'a> Scan<'a> {
    pub fn new(all: &'a [u8], pos: usize, binary: bool) -> Scan<'a> {
        Scan { all, pos, binary }
    }

    /// Gives a place in the file to an error that has none.
    pub fn locate(&self, mut e: XtError, at: usize) -> XtError {
        if e.place == Place::File {
            e.place = place(self.all, self.binary, at);
        }
        e
    }

    #[cold]
    pub fn error(&self, m: impl Into<String>) -> XtError {
        self.locate(XtError::new(ErrorKind::Syntax, m), self.pos)
    }

    /// Bytes that are left. Every value takes one at least.
    pub fn left(&self) -> usize {
        self.all.len().saturating_sub(self.pos)
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let got = self.all.get(self.pos..).and_then(|b| b.first_chunk::<N>());
        let got = *got.ok_or_else(|| self.error("the file ends too early"))?;
        self.pos += N;
        Ok(got)
    }

    /// The next letter of a text. Line breaks may stand anywhere and mean
    /// nothing.
    fn letter(&mut self) -> Result<u8> {
        while let Some(&b) = self.all.get(self.pos) {
            self.pos += 1;
            if b != b'\n' && b != b'\r' {
                return Ok(b);
            }
        }
        Err(self.error("the file ends too early"))
    }

    fn peek(&mut self) -> Option<u8> {
        while let Some(&b) = self.all.get(self.pos) {
            if b != b'\n' && b != b'\r' {
                return Some(b);
            }
            self.pos += 1;
        }
        None
    }

    /// A number of a text without the space behind it.
    fn token(&mut self, buf: &mut [u8; 48]) -> Result<usize> {
        while self.peek() == Some(b' ') {
            self.pos += 1;
        }
        let mut n = 0;
        while let Some(b) = self.peek() {
            if !matches!(b, b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E') {
                break;
            }
            if n == buf.len() {
                return Err(self.error("this number has too many digits"));
            }
            buf[n] = b;
            n += 1;
            self.pos += 1;
        }
        if n == 0 {
            return Err(match self.peek() {
                Some(b) => self.error(format!("expected a number but found {:?}", b as char)),
                None => self.error("the file ends too early"),
            });
        }
        if self.peek() == Some(b' ') {
            self.pos += 1;
        }
        Ok(n)
    }

    fn whole(&mut self) -> Result<i64> {
        let mut buf = [0; 48];
        let n = self.token(&mut buf)?;
        let text = std::str::from_utf8(&buf[..n]).unwrap_or("");
        text.parse().map_err(|_| self.error(format!("{text} is no whole number")))
    }

    /// Type `u`.
    pub fn byte(&mut self) -> Result<i64> {
        if self.binary {
            return Ok(self.take::<1>()?[0] as i64);
        }
        self.whole()
    }

    /// Type `n`.
    pub fn short(&mut self) -> Result<i64> {
        if self.binary {
            return Ok(i16::from_be_bytes(self.take()?) as i64);
        }
        self.whole()
    }

    /// Type `d`.
    pub fn int(&mut self) -> Result<i64> {
        if self.binary {
            return Ok(i32::from_be_bytes(self.take()?) as i64);
        }
        self.whole()
    }

    /// Type `p`, the index of a node, or 0 for none. The binary form adds one to
    /// it, and puts large ones into two numbers.
    pub fn pointer(&mut self) -> Result<u32> {
        let i = if self.binary {
            match self.short()? {
                n if n > 0 => n - 1,
                n => {
                    let high = u16::from_be_bytes(self.take()?) as i64;
                    high * 32767 + (-n - 1)
                }
            }
        } else {
            self.whole()?
        };
        u32::try_from(i).map_err(|_| self.error(format!("{i} is no number of a node")))
    }

    /// Type `f`. A value that is missing is no number.
    pub fn real(&mut self) -> Result<f64> {
        let x = if self.binary {
            let x = f64::from_be_bytes(self.take()?);
            if x == NULL {
                return Ok(f64::NAN);
            }
            x
        } else {
            while self.peek() == Some(b' ') {
                self.pos += 1;
            }
            if self.peek() == Some(b'?') {
                self.pos += 1;
                return Ok(f64::NAN);
            }
            let mut buf = [0; 48];
            let n = self.token(&mut buf)?;
            let text = std::str::from_utf8(&buf[..n]).unwrap_or("");
            text.parse::<f64>().map_err(|_| self.error(format!("{text} is no number")))?
        };
        if x.is_finite() { Ok(x) } else { Err(self.error("this number is infinite")) }
    }

    /// Types `v` and `h`. In a text, one question mark stands for a whole vector.
    pub fn vector(&mut self) -> Result<[f64; 3]> {
        if !self.binary && self.peek() == Some(b'?') {
            self.pos += 1;
            return Ok([f64::NAN; 3]);
        }
        Ok([self.real()?, self.real()?, self.real()?])
    }

    /// Type `c`.
    pub fn char(&mut self) -> Result<u8> {
        if self.binary { Ok(self.take::<1>()?[0]) } else { self.letter() }
    }

    /// Type `l`.
    pub fn logical(&mut self) -> Result<bool> {
        match (self.binary, self.char()?) {
            (true, 0) | (false, b'F') => Ok(false),
            (true, 1) | (false, b'T') => Ok(true),
            _ => Err(self.error("expected true or false")),
        }
    }

    /// Type `w`.
    pub fn wide(&mut self) -> Result<i64> {
        if self.binary {
            return Ok(u16::from_be_bytes(self.take()?) as i64);
        }
        self.whole()
    }

    /// `n` letters.
    pub fn letters(&mut self, n: i64) -> Result<Vec<u8>> {
        let n = usize::try_from(n).ok().filter(|&n| n <= self.left());
        let n = n.ok_or_else(|| self.error("a string is longer than the file"))?;
        (0..n).map(|_| self.char()).collect()
    }

    /// Whether the next byte can start an instruction instead of a number.
    pub fn at_instruction(&mut self) -> bool {
        let next = if self.binary { self.all.get(self.pos).copied() } else { self.peek() };
        next.is_some_and(|b| b.is_ascii_uppercase())
    }
}

/// The line or byte of a position.
pub fn place(all: &[u8], binary: bool, at: usize) -> Place {
    if binary {
        return Place::Byte(at);
    }
    let before = &all[..at.min(all.len())];
    Place::Line(1 + before.iter().filter(|&&b| b == b'\n').count())
}
