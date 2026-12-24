//! The small expression language used in model files.
//!
//! Source text is parsed to an [`ast::Ast`], names are resolved and constants
//! folded, and the result is flattened to [`Code`] that runs without allocating.

mod ast;
mod code;
mod ops;
mod parser;

pub use code::{Code, Resolved, STACK, compile};
pub use ops::MathFault;
pub use parser::{is_reserved, parse};

/// An error in the text of an expression.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message} (at character {position})")]
pub struct ExprError {
    /// 1-based character position in the expression.
    pub position: usize,
    /// What is wrong.
    pub message: String,
}

impl ExprError {
    pub(crate) fn new(position: usize, message: impl Into<String>) -> Self {
        Self {
            position,
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests;
