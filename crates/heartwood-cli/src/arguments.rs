//! Takes a command line apart.

use crate::Failure;

/// An option of a command.
pub struct Opt {
    /// With its dashes, and a short form if there is one.
    pub names: &'static [&'static str],
    /// What to call its value, or nothing for a switch.
    pub value: &'static str,
    pub help: &'static str,
}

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

    /// A number larger than 0, if the option is there.
    pub fn number(&self, name: &str) -> Result<Option<f64>, Failure> {
        let Some(text) = self.text(name) else { return Ok(None) };
        match text.parse() {
            Ok(x) if x > 0.0 && f64::is_finite(x) => Ok(Some(x)),
            _ => Err(Failure::usage(format!("{name} must be a number above 0, not {text:?}"))),
        }
    }
}
