//! The error that stops the program when an input file is wrong.

/// A problem on one line of an input file; main prints it as `error: <path>:<line>: <message>`.
#[derive(Debug)]
pub struct ShopError {
    pub line: usize,
    pub message: String,
}

impl ShopError {
    pub fn new(line: usize, message: impl Into<String>) -> ShopError {
        ShopError { line, message: message.into() }
    }
}
