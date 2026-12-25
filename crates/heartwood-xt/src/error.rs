use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ErrorKind {
    /// The bytes break the rules of the format, or the file ends too early.
    Syntax,
    /// Something is referred to but is not in the file, or it is of another
    /// type than its place asks for.
    Missing,
    /// A number, a list or a chain of nodes makes no sense.
    Value,
    /// The file is fine, but this reader cannot handle what it says.
    Unsupported,
    /// The faces do not form a closed solid.
    Topology,
    /// The solid is fine, but an edge lies farther from its faces than the
    /// checker of the kernel allows unless it is told so.
    Accuracy,
}

/// A node of the file, as errors name it.
#[derive(Clone, PartialEq, Debug)]
pub struct NodeName {
    /// The name of its type in the reference, such as `BLENDED_EDGE`.
    pub kind: String,
    /// The number that other nodes refer to it by.
    pub index: u32,
}

impl fmt::Display for NodeName {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} {}", self.kind, self.index)
    }
}

/// Where something is in a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// The file as a whole.
    File,
    /// A line of a text file, counted from 1.
    Line(usize),
    /// A byte of a binary file, counted from 0.
    Byte(usize),
}

/// What is wrong in a file, and where.
#[derive(Clone, PartialEq, Debug)]
pub struct XtError {
    pub kind: ErrorKind,
    pub place: Place,
    pub node: Option<Box<NodeName>>,
    pub message: String,
}

/// Something in a file that was left out or looks wrong, although the rest could
/// be read.
pub type Warning = XtError;

pub type Result<T> = std::result::Result<T, XtError>;

impl XtError {
    #[cold]
    pub(crate) fn new(kind: ErrorKind, message: impl Into<String>) -> XtError {
        XtError { kind, place: Place::File, node: None, message: message.into() }
    }
}

impl fmt::Display for XtError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.place {
            Place::File => {}
            Place::Line(n) => write!(f, "line {n}: ")?,
            Place::Byte(n) => write!(f, "byte {n}: ")?,
        }
        if let Some(node) = &self.node {
            write!(f, "{node}: ")?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for XtError {}
