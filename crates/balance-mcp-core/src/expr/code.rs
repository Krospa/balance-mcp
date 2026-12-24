use super::ExprError;
use super::ast::Ast;
use super::ops::{Binary, MathFault, Unary};

/// Size of the evaluation stack that [`Code::eval`] needs.
pub const STACK: usize = 64;

/// What a name in an expression refers to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Resolved {
    /// A value that never changes during a run.
    Constant(f64),
    /// An index into the run's value array.
    Slot(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Op {
    Const(f64),
    Slot(u32),
    Unary(Unary),
    Binary(Binary),
    /// Binary operation whose right side is a constant.
    WithConst(Binary, f64),
    /// Binary operation whose right side is a slot.
    WithSlot(Binary, u32),
    JumpIfZero(u32),
    Jump(u32),
}

/// A compiled expression.
#[derive(Debug, Clone, PartialEq)]
pub struct Code {
    ops: Vec<Op>,
    slots: Vec<usize>,
}

impl Code {
    /// Slots that the expression reads, without duplicates.
    pub fn slots(&self) -> &[usize] {
        &self.slots
    }

    /// Evaluates the expression.
    ///
    /// # Errors
    /// Returns a fault instead of ever producing infinity or NaN.
    #[inline]
    pub fn eval(&self, values: &[f64], stack: &mut [f64; STACK]) -> Result<f64, MathFault> {
        match self.ops.as_slice() {
            [Op::Const(c)] => return Ok(*c),
            [Op::Slot(s)] => return Ok(values[*s as usize]),
            _ => {}
        }
        let mut top = 0;
        let mut pc = 0;
        while let Some(op) = self.ops.get(pc) {
            pc += 1;
            match *op {
                Op::Const(c) => {
                    stack[top] = c;
                    top += 1;
                }
                Op::Slot(s) => {
                    stack[top] = values[s as usize];
                    top += 1;
                }
                Op::Unary(op) => stack[top - 1] = op.apply(stack[top - 1])?,
                Op::Binary(op) => {
                    top -= 1;
                    stack[top - 1] = op.apply(stack[top - 1], stack[top])?;
                }
                Op::WithConst(op, c) => stack[top - 1] = op.apply(stack[top - 1], c)?,
                Op::WithSlot(op, s) => {
                    stack[top - 1] = op.apply(stack[top - 1], values[s as usize])?;
                }
                Op::JumpIfZero(target) => {
                    top -= 1;
                    if stack[top] == 0.0 {
                        pc = target as usize;
                    }
                }
                Op::Jump(target) => pc = target as usize,
            }
        }
        Ok(stack[0])
    }
}

/// Resolves names, folds constants and flattens an expression.
///
/// # Errors
/// Returns an error for a name that `resolve` rejects, or when the expression
/// needs more than [`STACK`] intermediate values.
pub fn compile(
    ast: &Ast,
    resolve: &dyn Fn(&str) -> Result<Resolved, String>,
) -> Result<Code, ExprError> {
    let node = lower(ast, resolve)?;
    let mut code = Code {
        ops: Vec::new(),
        slots: Vec::new(),
    };
    let depth = emit(&node, &mut code);
    if depth > STACK {
        return Err(ExprError::new(1, "expression is too complex"));
    }
    code.slots.sort_unstable();
    code.slots.dedup();
    Ok(code)
}

enum Node {
    Const(f64),
    Slot(usize),
    Unary(Unary, Box<Node>),
    Binary(Binary, Box<Node>, Box<Node>),
    If(Box<Node>, Box<Node>, Box<Node>),
}

fn lower(ast: &Ast, resolve: &dyn Fn(&str) -> Result<Resolved, String>) -> Result<Node, ExprError> {
    Ok(match ast {
        Ast::Number(n) => Node::Const(*n),
        Ast::Name(name, position) => match resolve(name) {
            Ok(Resolved::Constant(c)) => Node::Const(c),
            Ok(Resolved::Slot(s)) => Node::Slot(s),
            Err(message) => return Err(ExprError::new(*position, message)),
        },
        // An operation that faults on constants is kept, because it may sit in a
        // branch that is never taken. It is reported if a run reaches it.
        Ast::Unary(op, a) => match lower(a, resolve)? {
            Node::Const(c) if op.apply(c).is_ok() => Node::Const(op.apply(c).unwrap_or(c)),
            a => Node::Unary(*op, Box::new(a)),
        },
        Ast::Binary(op, a, b) => {
            let (a, b) = (lower(a, resolve)?, lower(b, resolve)?);
            if let (Node::Const(x), Node::Const(y)) = (&a, &b)
                && let Ok(v) = op.apply(*x, *y)
            {
                return Ok(Node::Const(v));
            }
            Node::Binary(*op, Box::new(a), Box::new(b))
        }
        Ast::If(c, a, b) => {
            // Lower both sides even when one is dead, so that typos are found.
            let (c, a, b) = (lower(c, resolve)?, lower(a, resolve)?, lower(b, resolve)?);
            match c {
                Node::Const(0.0) => b,
                Node::Const(_) => a,
                c => Node::If(Box::new(c), Box::new(a), Box::new(b)),
            }
        }
    })
}

/// Appends a node and returns how many stack places it needs.
fn emit(node: &Node, code: &mut Code) -> usize {
    match node {
        Node::Const(c) => {
            code.ops.push(Op::Const(*c));
            1
        }
        Node::Slot(s) => {
            code.slots.push(*s);
            code.ops.push(Op::Slot(*s as u32));
            1
        }
        Node::Unary(op, a) => {
            let depth = emit(a, code);
            code.ops.push(Op::Unary(*op));
            depth
        }
        Node::Binary(op, a, b) => {
            let left = emit(a, code);
            match **b {
                Node::Const(c) => {
                    code.ops.push(Op::WithConst(*op, c));
                    left
                }
                Node::Slot(s) => {
                    code.slots.push(s);
                    code.ops.push(Op::WithSlot(*op, s as u32));
                    left
                }
                _ => {
                    let right = emit(b, code);
                    code.ops.push(Op::Binary(*op));
                    left.max(right + 1)
                }
            }
        }
        Node::If(c, a, b) => {
            let condition = emit(c, code);
            let to_else = code.ops.len();
            code.ops.push(Op::JumpIfZero(0));
            let then = emit(a, code);
            let to_end = code.ops.len();
            code.ops.push(Op::Jump(0));
            code.ops[to_else] = Op::JumpIfZero(code.ops.len() as u32);
            let otherwise = emit(b, code);
            code.ops[to_end] = Op::Jump(code.ops.len() as u32);
            condition.max(then).max(otherwise)
        }
    }
}
