/// A calculation that has no usable result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MathFault {
    /// The right side of `/` or `%` was zero.
    #[error("division by zero")]
    DivideByZero,
    /// The result was infinite or not a number.
    #[error("result is not a finite number")]
    NotFinite,
}

/// One-argument operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unary {
    /// `-a`
    Neg,
    /// `not a`
    Not,
    /// `floor(a)`
    Floor,
    /// `ceil(a)`
    Ceil,
    /// `abs(a)`
    Abs,
    /// `sqrt(a)`
    Sqrt,
    /// `exp(a)`
    Exp,
    /// `ln(a)`
    Ln,
}

/// Two-argument operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binary {
    /// `a + b`
    Add,
    /// `a - b`
    Sub,
    /// `a * b`
    Mul,
    /// `a / b`
    Div,
    /// `a % b`, with the sign of `a`
    Rem,
    /// `min(a, b)`
    Min,
    /// `max(a, b)`
    Max,
    /// `pow(a, b)`
    Pow,
    /// `a < b`
    Lt,
    /// `a <= b`
    Le,
    /// `a > b`
    Gt,
    /// `a >= b`
    Ge,
    /// `a == b`
    Eq,
    /// `a != b`
    Ne,
}

fn finite(v: f64) -> Result<f64, MathFault> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err(MathFault::NotFinite)
    }
}

fn truth(v: bool) -> Result<f64, MathFault> {
    Ok(if v { 1.0 } else { 0.0 })
}

impl Unary {
    // Transcendental functions come from `libm`, not the platform, so that every
    // operating system produces the same bits.
    #[inline(always)]
    pub(super) fn apply(self, a: f64) -> Result<f64, MathFault> {
        match self {
            Unary::Neg => Ok(-a),
            Unary::Not => truth(a == 0.0),
            Unary::Floor => Ok(a.floor()),
            Unary::Ceil => Ok(a.ceil()),
            Unary::Abs => Ok(a.abs()),
            Unary::Sqrt => finite(a.sqrt()),
            Unary::Exp => finite(libm::exp(a)),
            Unary::Ln => finite(libm::log(a)),
        }
    }
}

impl Binary {
    #[inline(always)]
    pub(super) fn apply(self, a: f64, b: f64) -> Result<f64, MathFault> {
        match self {
            Binary::Add => finite(a + b),
            Binary::Sub => finite(a - b),
            Binary::Mul => finite(a * b),
            Binary::Div if b == 0.0 => Err(MathFault::DivideByZero),
            Binary::Div => finite(a / b),
            Binary::Rem if b == 0.0 => Err(MathFault::DivideByZero),
            Binary::Rem => finite(a % b),
            Binary::Min => Ok(if b < a { b } else { a }),
            Binary::Max => Ok(if b > a { b } else { a }),
            Binary::Pow => finite(libm::pow(a, b)),
            Binary::Lt => truth(a < b),
            Binary::Le => truth(a <= b),
            Binary::Gt => truth(a > b),
            Binary::Ge => truth(a >= b),
            Binary::Eq => truth(a == b),
            Binary::Ne => truth(a != b),
        }
    }
}
