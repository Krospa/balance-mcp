use super::ExprError;
use super::ast::Ast;
use super::ops::{Binary, Unary};

const MAX_LENGTH: usize = 4096;
/// Bounds the depth of the tree, which later stages walk recursively.
const MAX_TOKENS: usize = 512;
const MAX_NESTING: usize = 32;

const FUNCTIONS: &[&str] = &[
    "if", "min", "max", "clamp", "floor", "ceil", "abs", "sqrt", "pow", "exp", "ln",
];

/// Whether a name belongs to the language and cannot be used as an ID.
pub fn is_reserved(name: &str) -> bool {
    matches!(name, "t" | "and" | "or" | "not") || FUNCTIONS.contains(&name)
}

/// Parses an expression.
///
/// # Errors
/// Returns the first syntax error with its position.
pub fn parse(source: &str) -> Result<Ast, ExprError> {
    let chars: Vec<char> = source.chars().collect();
    if chars.len() > MAX_LENGTH {
        return Err(ExprError::new(
            1,
            format!("expression is longer than {MAX_LENGTH} characters"),
        ));
    }
    let tokens = tokenize(&chars)?;
    if tokens.len() > MAX_TOKENS {
        return Err(ExprError::new(
            1,
            "expression is too long; split it into derived values",
        ));
    }
    let mut p = Parser {
        tokens,
        next: 0,
        depth: 0,
    };
    let ast = p.or()?;
    match p.peek() {
        Token::End => Ok(ast),
        other => Err(p.error(format!("unexpected {}", other.describe()))),
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Symbol(&'static str),
    End,
}

impl Token {
    fn describe(&self) -> String {
        match self {
            Token::Number(n) => format!("number {n}"),
            Token::Name(n) => format!("'{n}'"),
            Token::Symbol(s) => format!("'{s}'"),
            Token::End => "end of expression".into(),
        }
    }
}

fn tokenize(c: &[char]) -> Result<Vec<(Token, usize)>, ExprError> {
    // Two-character symbols first, so that `<=` is not read as `<`.
    const SYMBOLS: &[&str] = &[
        "<=", ">=", "==", "!=", "<", ">", "+", "-", "*", "/", "%", "(", ")", ",",
    ];
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let start = i;
        if c[i].is_whitespace() {
            i += 1;
            continue;
        }
        let token = if c[i].is_ascii_digit() || c[i] == '.' {
            i = number_end(c, i);
            let text: String = c[start..i].iter().collect();
            match text.parse::<f64>() {
                Ok(n) if n.is_finite() => Token::Number(n),
                _ => {
                    return Err(ExprError::new(
                        start + 1,
                        format!("'{text}' is not a number"),
                    ));
                }
            }
        } else if c[i].is_ascii_alphabetic() || c[i] == '_' {
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '_' || c[i] == '.') {
                i += 1;
            }
            Token::Name(c[start..i].iter().collect())
        } else {
            let rest: String = c[i..c.len().min(i + 2)].iter().collect();
            let Some(s) = SYMBOLS.iter().find(|s| rest.starts_with(**s)) else {
                let hint = match c[i] {
                    '=' => "; use '==' to compare",
                    '&' => "; use 'and'",
                    '|' => "; use 'or'",
                    '!' => "; use 'not'",
                    '^' => "; use 'pow(a, b)'",
                    '?' => "; use 'if(condition, a, b)'",
                    _ => "",
                };
                return Err(ExprError::new(
                    start + 1,
                    format!("unexpected character '{}'{hint}", c[i]),
                ));
            };
            i += s.len();
            Token::Symbol(s)
        };
        out.push((token, start + 1));
    }
    out.push((Token::End, c.len() + 1));
    Ok(out)
}

fn number_end(c: &[char], mut i: usize) -> usize {
    while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
        i += 1;
    }
    if i < c.len() && matches!(c[i], 'e' | 'E') {
        let sign = usize::from(matches!(c.get(i + 1), Some('+' | '-')));
        if c.get(i + 1 + sign).is_some_and(char::is_ascii_digit) {
            i += 1 + sign;
            while i < c.len() && c[i].is_ascii_digit() {
                i += 1;
            }
        }
    }
    i
}

struct Parser {
    tokens: Vec<(Token, usize)>,
    next: usize,
    depth: usize,
}

type Parsed = Result<Ast, ExprError>;

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.next].0
    }

    fn position(&self) -> usize {
        self.tokens[self.next].1
    }

    fn error(&self, message: impl Into<String>) -> ExprError {
        ExprError::new(self.position(), message)
    }

    fn advance(&mut self) {
        // The final `End` token is never consumed.
        if self.next + 1 < self.tokens.len() {
            self.next += 1;
        }
    }

    fn take_symbol(&mut self, symbol: &str) -> bool {
        let hit = matches!(self.peek(), Token::Symbol(s) if *s == symbol);
        if hit {
            self.advance();
        }
        hit
    }

    fn take_word(&mut self, word: &str) -> bool {
        let hit = matches!(self.peek(), Token::Name(n) if n == word);
        if hit {
            self.advance();
        }
        hit
    }

    fn nested(&mut self, f: impl FnOnce(&mut Self) -> Parsed) -> Parsed {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return Err(self.error(format!(
                "expression is nested more than {MAX_NESTING} levels"
            )));
        }
        let out = f(self);
        self.depth -= 1;
        out
    }

    fn or(&mut self) -> Parsed {
        let mut a = self.and()?;
        while self.take_word("or") {
            let b = self.and()?;
            a = Ast::branch(a, Ast::Number(1.0), Ast::truthy(b));
        }
        Ok(a)
    }

    fn and(&mut self) -> Parsed {
        let mut a = self.not()?;
        while self.take_word("and") {
            let b = self.not()?;
            a = Ast::branch(a, Ast::truthy(b), Ast::Number(0.0));
        }
        Ok(a)
    }

    fn not(&mut self) -> Parsed {
        if self.take_word("not") {
            return Ok(Ast::unary(Unary::Not, self.nested(Self::not)?));
        }
        self.comparison()
    }

    fn comparison_operator(&mut self) -> Option<Binary> {
        let op = match self.peek() {
            Token::Symbol("<") => Binary::Lt,
            Token::Symbol("<=") => Binary::Le,
            Token::Symbol(">") => Binary::Gt,
            Token::Symbol(">=") => Binary::Ge,
            Token::Symbol("==") => Binary::Eq,
            Token::Symbol("!=") => Binary::Ne,
            _ => return None,
        };
        self.advance();
        Some(op)
    }

    fn comparison(&mut self) -> Parsed {
        let a = self.sum()?;
        let Some(op) = self.comparison_operator() else {
            return Ok(a);
        };
        let b = self.sum()?;
        let after = self.next;
        if self.comparison_operator().is_some() {
            self.next = after;
            return Err(self.error("comparisons cannot be chained; use 'a < b and b < c'"));
        }
        Ok(Ast::binary(op, a, b))
    }

    fn sum(&mut self) -> Parsed {
        let mut a = self.product()?;
        loop {
            let op = if self.take_symbol("+") {
                Binary::Add
            } else if self.take_symbol("-") {
                Binary::Sub
            } else {
                return Ok(a);
            };
            a = Ast::binary(op, a, self.product()?);
        }
    }

    fn product(&mut self) -> Parsed {
        let mut a = self.negation()?;
        loop {
            let op = if self.take_symbol("*") {
                Binary::Mul
            } else if self.take_symbol("/") {
                Binary::Div
            } else if self.take_symbol("%") {
                Binary::Rem
            } else {
                return Ok(a);
            };
            a = Ast::binary(op, a, self.negation()?);
        }
    }

    fn negation(&mut self) -> Parsed {
        if self.take_symbol("-") {
            return Ok(Ast::unary(Unary::Neg, self.nested(Self::negation)?));
        }
        self.primary()
    }

    fn primary(&mut self) -> Parsed {
        let position = self.position();
        match self.peek().clone() {
            Token::Number(n) => {
                self.advance();
                Ok(Ast::Number(n))
            }
            Token::Name(name) if !matches!(name.as_str(), "and" | "or" | "not") => {
                self.advance();
                if self.take_symbol("(") {
                    let args = self.arguments()?;
                    return call(&name, args, position);
                }
                if FUNCTIONS.contains(&name.as_str()) {
                    return Err(ExprError::new(
                        position,
                        format!("'{name}' is a function; write '{name}(...)'"),
                    ));
                }
                Ok(Ast::Name(name, position))
            }
            Token::Symbol("(") => {
                self.advance();
                let inner = self.nested(Self::or)?;
                if self.take_symbol(")") {
                    Ok(inner)
                } else {
                    Err(self.error("expected ')'"))
                }
            }
            other => Err(self.error(format!(
                "expected a number, name or '(', found {}",
                other.describe()
            ))),
        }
    }

    fn arguments(&mut self) -> Result<Vec<Ast>, ExprError> {
        let mut args = Vec::new();
        if self.take_symbol(")") {
            return Ok(args);
        }
        loop {
            args.push(self.nested(Self::or)?);
            if self.take_symbol(")") {
                return Ok(args);
            }
            if !self.take_symbol(",") {
                return Err(self.error("expected ',' or ')'"));
            }
        }
    }
}

fn call(name: &str, args: Vec<Ast>, position: usize) -> Parsed {
    let count = args.len();
    let mut args = args.into_iter();
    let mut next = || args.next().unwrap_or(Ast::Number(0.0));
    let unary = |op, a| Ok(Ast::unary(op, a));
    match (name, count) {
        ("if", 3) => Ok(Ast::branch(next(), next(), next())),
        ("clamp", 3) => {
            let (x, low, high) = (next(), next(), next());
            let capped = Ast::binary(Binary::Min, x, high);
            Ok(Ast::binary(Binary::Max, capped, low))
        }
        ("min" | "max", 2..) => {
            let op = if name == "min" {
                Binary::Min
            } else {
                Binary::Max
            };
            let first = next();
            Ok(args.fold(first, |a, b| Ast::binary(op, a, b)))
        }
        ("pow", 2) => Ok(Ast::binary(Binary::Pow, next(), next())),
        ("floor", 1) => unary(Unary::Floor, next()),
        ("ceil", 1) => unary(Unary::Ceil, next()),
        ("abs", 1) => unary(Unary::Abs, next()),
        ("sqrt", 1) => unary(Unary::Sqrt, next()),
        ("exp", 1) => unary(Unary::Exp, next()),
        ("ln", 1) => unary(Unary::Ln, next()),
        _ if FUNCTIONS.contains(&name) => {
            let wanted = match name {
                "if" | "clamp" => "3 arguments",
                "min" | "max" => "2 or more arguments",
                "pow" => "2 arguments",
                _ => "1 argument",
            };
            Err(ExprError::new(
                position,
                format!("'{name}' takes {wanted}, got {count}"),
            ))
        }
        _ => Err(ExprError::new(
            position,
            format!(
                "unknown function '{name}'; available: {}",
                FUNCTIONS.join(", ")
            ),
        )),
    }
}
