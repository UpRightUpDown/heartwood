//! Takes a command line apart.

use crate::Failure;
use heartwood::math::{Vec3, vec::vec3};

/// An option of a command.
pub struct Opt {
    /// With its dashes, and a short form if there is one.
    pub names: &'static [&'static str],
    /// What to call its value, or nothing for a switch.
    pub value: &'static str,
    pub help: &'static str,
}

/// x and y, and z if it was given.
pub type Point = (f64, f64, Option<f64>);

/// What is left after the options were taken out.
pub struct Arguments {
    pub files: Vec<String>,
    found: Vec<(&'static str, String)>,
}

impl Arguments {
    pub fn parse(
        args: impl Iterator<Item = String>,
        options: &[&'static [Opt]],
    ) -> Result<Arguments, Failure> {
        let mut out = Arguments { files: Vec::new(), found: Vec::new() };
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if arg == "--" {
                out.files.extend(args);
                break;
            }
            if arg == "-" || !arg.starts_with('-') {
                out.files.push(arg);
                continue;
            }
            // Both `--chord 0.1` and `--chord=0.1`.
            let (name, joined) = match arg.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (&arg[..], None),
            };
            let all = options.iter().copied().flatten();
            let Some(option) = all.into_iter().find(|o| o.names.contains(&name)) else {
                return Err(Failure::usage(format!("there is no option {name}")));
            };
            let value = match (option.value, joined) {
                ("", None) => String::new(),
                ("", Some(_)) => {
                    return Err(Failure::usage(format!("{name} takes no value")));
                }
                (_, Some(value)) => value,
                (what, None) => args
                    .next()
                    .ok_or_else(|| Failure::usage(format!("{name} needs a value: {what}")))?,
            };
            if out.text(option.names[0]).is_some() {
                return Err(Failure::usage(format!("{name} is given twice")));
            }
            out.found.push((option.names[0], value));
        }
        Ok(out)
    }

    pub fn has(&self, name: &str) -> bool {
        self.text(name).is_some()
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.found.iter().find(|f| f.0 == name).map(|f| &f.1[..])
    }

    /// A version of a file, counted from 1, as its place from 0.
    pub fn version(&self) -> Result<Option<usize>, Failure> {
        let Some(text) = self.text("--version") else { return Ok(None) };
        match text.parse::<usize>() {
            Ok(n) if n > 0 => Ok(Some(n - 1)),
            _ => Err(Failure::usage(format!("--version must be 1 or more, not {text:?}"))),
        }
    }

    /// Three numbers with commas between them, if the option is there.
    pub fn vector(&self, name: &str) -> Result<Option<Vec3>, Failure> {
        let Some(text) = self.text(name) else { return Ok(None) };
        let list: Vec<f64> = text.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        match list[..] {
            [x, y, z] if text.split(',').count() == 3 && (x + y + z).is_finite() => {
                Ok(Some(vec3(x, y, z)))
            }
            _ => Err(Failure::usage(format!("{name} must be like 0,0,2.5, not {text:?}"))),
        }
    }

    /// One or two numbers larger than 0 with a comma between them, at least `least`.
    pub fn numbers(&self, name: &str, least: usize) -> Result<Option<Vec<f64>>, Failure> {
        let Some(text) = self.text(name) else { return Ok(None) };
        let list: Vec<f64> = text.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        let good = |x: &f64| *x > 0.0 && x.is_finite();
        if list.len() == text.split(',').count()
            && (least..=2).contains(&list.len())
            && list.iter().all(good)
        {
            return Ok(Some(list));
        }
        let form = if least == 2 { "10,5" } else { "10 or 10,90" };
        Err(Failure::usage(format!("{name} must be like {form}, not {text:?}")))
    }

    /// Points of two or three numbers with semicolons between them.
    pub fn points(&self, name: &str) -> Result<Option<Vec<Point>>, Failure> {
        let Some(text) = self.text(name) else { return Ok(None) };
        let point = |one: &str| -> Option<Point> {
            let list: Vec<f64> = one.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            let whole = list.len() == one.split(',').count() && list.iter().all(|x| x.is_finite());
            match list[..] {
                [x, y] if whole => Some((x, y, None)),
                [x, y, z] if whole => Some((x, y, Some(z))),
                _ => None,
            }
        };
        let all: Option<Vec<Point>> = text.split(';').map(point).collect();
        let wrong = || Failure::usage(format!("{name} must be like 10,5 or 10,5,2, not {text:?}"));
        all.map(Some).ok_or_else(wrong)
    }

    /// A number larger than 0, if the option is there.
    pub fn number(&self, name: &str) -> Result<Option<f64>, Failure> {
        let Some(text) = self.text(name) else { return Ok(None) };
        match text.parse() {
            Ok(x) if x > 0.0 && f64::is_finite(x) => Ok(Some(x)),
            _ => Err(Failure::usage(format!("{name} must be a number above 0, not {text:?}"))),
        }
    }
}
