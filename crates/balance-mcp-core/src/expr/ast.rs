use super::ops::{Binary, Unary};

/// A parsed expression. Names are not resolved yet.
#[derive(Debug, Clone, PartialEq)]
pub enum Ast {
    /// A literal number.
    Number(f64),
    /// A name and its 1-based character position.
    Name(String, usize),
    /// A one-argument operation.
    Unary(Unary, Box<Ast>),
    /// A two-argument operation.
    Binary(Binary, Box<Ast>, Box<Ast>),
    /// `if(condition, then, else)`; only the chosen branch is evaluated.
    If(Box<Ast>, Box<Ast>, Box<Ast>),
}

impl Ast {
    pub(super) fn unary(op: Unary, a: Ast) -> Ast {
        Ast::Unary(op, Box::new(a))
    }

    pub(super) fn binary(op: Binary, a: Ast, b: Ast) -> Ast {
        Ast::Binary(op, Box::new(a), Box::new(b))
    }

    pub(super) fn branch(c: Ast, a: Ast, b: Ast) -> Ast {
        Ast::If(Box::new(c), Box::new(a), Box::new(b))
    }

    /// Normalises any non-zero value to 1.
    pub(super) fn truthy(a: Ast) -> Ast {
        Ast::binary(Binary::Ne, a, Ast::Number(0.0))
    }
}
