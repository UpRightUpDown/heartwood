use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ErrorKind {
    /// The text breaks the rules of ISO 10303-21.
    Syntax,
    /// An instance is referred to but does not exist.
    Missing,
    /// An instance is of another type than its place asks for.
    Type,
    /// A number or list has a value that makes no sense.
    Value,
    /// The file is fine, but this reader cannot handle what it says.
    Unsupported,
    /// The faces do not form a closed solid.
    Topology,
    /// The solid is fine, but an edge lies farther from its faces than the
    /// checker of the kernel allows unless it is told so.
    Accuracy,
}

#[derive(Debug)]
struct Inner {
    kind: ErrorKind,
    at: usize,
    line: usize,
    entity: Option<u64>,
    message: String,
}

/// What is wrong in a file, and where.
#[derive(Debug)]
pub struct StepError(Box<Inner>);

impl StepError {
    #[cold]
    pub(crate) fn new(kind: ErrorKind, at: usize, message: impl Into<String>) -> StepError {
        StepError(Box::new(Inner {
            kind,
            at,
            line: 0,
            entity: None,
            message: message.into(),
        }))
    }
    /// Names the instance the error belongs to, unless one is named already.
    pub(crate) fn entity(mut self, id: u64) -> StepError {
        self.0.entity.get_or_insert(id);
        self
    }
    /// Adds what follows from the problem.
    pub(crate) fn and(mut self, more: &str) -> StepError {
        self.0.message = format!("{}; {more}", self.0.message);
        self
    }
    /// Gives a place to an error that has none.
    pub(crate) fn place(&mut self, at: impl FnOnce(u64) -> Option<usize>) {
        if self.0.at == 0 {
            self.0.at = self.0.entity.and_then(at).unwrap_or(0);
        }
    }
    /// Turns the byte offset into a line number.
    pub(crate) fn locate(mut self, text: &[u8]) -> StepError {
        StepError::locate_all(std::slice::from_mut(&mut self), text);
        self
    }
    /// The same for many errors, with one walk over the text.
    pub(crate) fn locate_all(errors: &mut [StepError], text: &[u8]) {
        let mut errors: Vec<&mut Inner> = errors.iter_mut().map(|e| &mut *e.0).collect();
        errors.sort_by_key(|e| e.at);
        let (mut from, mut line) = (0, 1);
        for e in errors {
            let to = e.at.min(text.len());
            line += text[from..to].iter().filter(|&&b| b == b'\n').count();
            from = to;
            e.line = line;
        }
    }
    pub fn kind(&self) -> ErrorKind {
        self.0.kind
    }
    /// Line in the file, counted from 1.
    pub fn line(&self) -> usize {
        self.0.line
    }
    /// Number of the instance in which the problem was found.
    pub fn instance(&self) -> Option<u64> {
        self.0.entity
    }
    pub fn message(&self) -> &str {
        &self.0.message
    }
}

impl fmt::Display for StepError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "line {}: ", self.0.line)?;
        if let Some(id) = self.0.entity {
            write!(f, "#{id}: ")?;
        }
        f.write_str(&self.0.message)
    }
}

impl std::error::Error for StepError {}

/// Something in a file that was skipped or looks wrong, although the rest could
/// be read.
#[derive(Clone, PartialEq, Debug)]
pub struct Warning {
    pub kind: ErrorKind,
    /// Line in the file, counted from 1, or 0 for the file as a whole.
    pub line: usize,
    pub instance: Option<u64>,
    pub message: String,
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.line > 0 {
            write!(f, "line {}: ", self.line)?;
        }
        if let Some(id) = self.instance {
            write!(f, "#{id}: ")?;
        }
        f.write_str(&self.message)
    }
}

impl From<StepError> for Warning {
    fn from(e: StepError) -> Warning {
        Warning {
            kind: e.0.kind,
            line: e.0.line,
            instance: e.0.entity,
            message: e.0.message,
        }
    }
}
