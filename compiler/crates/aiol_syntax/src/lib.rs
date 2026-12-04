//! Lexer, parser, AST and formatter for AIOL.

pub mod ast;
pub mod fmt;
pub mod lexer;
pub mod parser;
pub mod token;

pub use fmt::format_file;
pub use parser::{parse_expr_str, parse_file, ParseResult};
