//! Embedded Ruby-subset interpreter used by the SketchCraft scripting
//! subsystem. It is deliberately not a full Ruby implementation: it supports
//! the core expression/statement grammar commonly used by small extension
//! scripts and delegates all SketchUp-style API calls to a `Host`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Tokens
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    Const(String),
    Kw(String),
    Op(String),
    Newline,
    Eof,
}

const KEYWORDS: &[&str] = &[
    "def", "end", "if", "elsif", "else", "unless", "while", "do", "return", "break", "next",
    "true", "false", "nil", "then", "and", "or", "not",
];

fn lex(src: &str) -> Result<Vec<(Tok, usize)>, RubyError> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;
    while i < chars.len() {
        let c = chars[i];
        match c {
            ' ' | '\t' | '\r' => {
                i += 1;
            }
            '\n' => {
                out.push((Tok::Newline, line));
                line += 1;
                i += 1;
            }
            '#' => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '"' | '\'' => {
                let quote = c;
                i += 1;
                let mut s = String::new();
                while i < chars.len() && chars[i] != quote {
                    let ch = chars[i];
                    if ch == '\\' && quote == '"' && i + 1 < chars.len() {
                        i += 1;
                        let esc = chars[i];
                        s.push(match esc {
                            'n' => '\n',
                            't' => '\t',
                            'r' => '\r',
                            '\\' => '\\',
                            '"' => '"',
                            '#' => '#',
                            other => other,
                        });
                    } else {
                        s.push(ch);
                    }
                    i += 1;
                }
                if i >= chars.len() {
                    return Err(RubyError::new("unterminated string literal", line));
                }
                i += 1;
                out.push((Tok::Str(s), line));
            }
            '0'..='9' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
                    i += 1;
                }
                if i + 1 < chars.len() && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                    i += 1;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                let text: String = chars[start..i].iter().filter(|c| **c != '_').collect();
                let n: f64 = text
                    .parse()
                    .map_err(|_| RubyError::new(format!("bad number '{text}'"), line))?;
                out.push((Tok::Num(n), line));
            }
            'A'..='Z' | 'a'..='z' | '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                if i < chars.len() && (chars[i] == '?' || chars[i] == '!') {
                    i += 1;
                }
                let text: String = chars[start..i].iter().collect();
                if KEYWORDS.contains(&text.as_str()) {
                    out.push((Tok::Kw(text), line));
                } else if text.chars().next().unwrap().is_uppercase() {
                    out.push((Tok::Const(text), line));
                } else {
                    out.push((Tok::Ident(text), line));
                }
            }
            _ => {
                let rest: String = chars[i..chars.len().min(i + 2)].iter().collect();
                let two = [
                    "==", "!=", "<=", ">=", "&&", "||", "**", "::", "=>", "+=", "-=", "*=", "/=",
                ];
                if let Some(op) = two.iter().find(|op| rest.starts_with(**op)) {
                    out.push((Tok::Op(op.to_string()), line));
                    i += 2;
                } else if "+-*/%<>=!.,()[]{}|;:".contains(c) {
                    out.push((Tok::Op(c.to_string()), line));
                    i += 1;
                } else {
                    return Err(RubyError::new(format!("unexpected character '{c}'"), line));
                }
            }
        }
    }
    out.push((Tok::Eof, line));
    Ok(out)
}

// ---------------------------------------------------------------------------
// Errors and values
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct RubyError {
    pub message: String,
    pub line: usize,
}

impl RubyError {
    pub fn new(message: impl Into<String>, line: usize) -> Self {
        Self {
            message: message.into(),
            line,
        }
    }
    pub fn plain(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            line: 0,
        }
    }
}

impl std::fmt::Display for RubyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.line > 0 {
            write!(f, "line {}: {}", self.line, self.message)
        } else {
            write!(f, "{}", self.message)
        }
    }
}

#[derive(Clone, Debug)]
pub enum Value {
    Nil,
    Bool(bool),
    Num(f64),
    Str(String),
    Array(Rc<RefCell<Vec<Value>>>),
    /// Opaque handle into the host application, with a type name for messages.
    Host(u32, String),
}

impl Value {
    pub fn array(items: Vec<Value>) -> Value {
        Value::Array(Rc::new(RefCell::new(items)))
    }
    pub fn host(id: u32, typename: &str) -> Value {
        Value::Host(id, typename.to_string())
    }
    pub fn truthy(&self) -> bool {
        match self {
            Value::Nil => false,
            Value::Bool(b) => *b,
            _ => true,
        }
    }
    pub fn type_name(&self) -> String {
        match self {
            Value::Nil => "NilClass".into(),
            Value::Bool(_) => "TrueClass/FalseClass".into(),
            Value::Num(_) => "Float".into(),
            Value::Str(_) => "String".into(),
            Value::Array(_) => "Array".into(),
            Value::Host(_, t) => t.clone(),
        }
    }
    pub fn to_display(&self) -> String {
        match self {
            Value::Nil => String::new(),
            Value::Bool(b) => b.to_string(),
            Value::Num(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    let s = format!("{:.6}", n);
                    s.trim_end_matches('0').trim_end_matches('.').to_string()
                }
            }
            Value::Str(s) => s.clone(),
            Value::Array(a) => {
                let items: Vec<String> = a.borrow().iter().map(|v| v.inspect()).collect();
                format!("[{}]", items.join(", "))
            }
            Value::Host(_, t) => format!("#<{}>", t),
        }
    }
    pub fn inspect(&self) -> String {
        match self {
            Value::Str(s) => format!("{:?}", s),
            _ => self.to_display(),
        }
    }
    pub fn as_num(&self, line: usize) -> Result<f64, RubyError> {
        match self {
            Value::Num(n) => Ok(*n),
            _ => Err(RubyError::new(
                format!("expected a number, got {}", self.type_name()),
                line,
            )),
        }
    }
    pub fn as_str(&self, line: usize) -> Result<String, RubyError> {
        match self {
            Value::Str(s) => Ok(s.clone()),
            _ => Err(RubyError::new(
                format!("expected a string, got {}", self.type_name()),
                line,
            )),
        }
    }
}

// ---------------------------------------------------------------------------
// AST
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Expr {
    Num(f64),
    Str(String),
    Bool(bool),
    Nil,
    Array(Vec<Expr>),
    Var(String, usize),
    Const(String, usize),
    Call {
        recv: Option<Box<Expr>>,
        name: String,
        args: Vec<Expr>,
        block: Option<Block>,
        line: usize,
    },
    Index {
        recv: Box<Expr>,
        index: Box<Expr>,
        line: usize,
    },
    Assign {
        name: String,
        value: Box<Expr>,
    },
    AttrAssign {
        recv: Box<Expr>,
        name: String,
        value: Box<Expr>,
        line: usize,
    },
    IndexAssign {
        recv: Box<Expr>,
        index: Box<Expr>,
        value: Box<Expr>,
        line: usize,
    },
    Binary {
        op: String,
        left: Box<Expr>,
        right: Box<Expr>,
        line: usize,
    },
    Unary {
        op: String,
        expr: Box<Expr>,
        line: usize,
    },
    If {
        branches: Vec<(Expr, Vec<Stmt>)>,
        else_body: Vec<Stmt>,
        line: usize,
    },
    While {
        cond: Box<Expr>,
        body: Vec<Stmt>,
        line: usize,
    },
    Return(Option<Box<Expr>>, usize),
    Break(usize),
    Next(usize),
}

#[derive(Clone, Debug)]
struct Block {
    params: Vec<String>,
    body: Vec<Stmt>,
}

#[derive(Clone, Debug)]
enum Stmt {
    Expr(Expr),
    Def {
        name: String,
        params: Vec<String>,
        body: Vec<Stmt>,
    },
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

struct Parser {
    toks: Vec<(Tok, usize)>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos.min(self.toks.len() - 1)].0
    }
    fn line(&self) -> usize {
        self.toks[self.pos.min(self.toks.len() - 1)].1
    }
    fn next(&mut self) -> (Tok, usize) {
        let t = self.toks[self.pos.min(self.toks.len() - 1)].clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }
    fn is_op(&self, op: &str) -> bool {
        matches!(self.peek(), Tok::Op(o) if o == op)
    }
    fn is_kw(&self, kw: &str) -> bool {
        matches!(self.peek(), Tok::Kw(k) if k == kw)
    }
    fn eat_op(&mut self, op: &str) -> bool {
        if self.is_op(op) {
            self.next();
            true
        } else {
            false
        }
    }
    fn eat_kw(&mut self, kw: &str) -> bool {
        if self.is_kw(kw) {
            self.next();
            true
        } else {
            false
        }
    }
    fn expect_op(&mut self, op: &str) -> Result<(), RubyError> {
        if self.eat_op(op) {
            Ok(())
        } else {
            Err(RubyError::new(
                format!("expected '{}', found {:?}", op, self.peek()),
                self.line(),
            ))
        }
    }
    fn expect_kw(&mut self, kw: &str) -> Result<(), RubyError> {
        if self.eat_kw(kw) {
            Ok(())
        } else {
            Err(RubyError::new(
                format!("expected '{}', found {:?}", kw, self.peek()),
                self.line(),
            ))
        }
    }
    fn expect_ident(&mut self) -> Result<String, RubyError> {
        match self.next() {
            (Tok::Ident(s), _) => Ok(s),
            (Tok::Kw(s), _) if s == "next" => Ok(s),
            (t, l) => Err(RubyError::new(format!("expected a name, found {:?}", t), l)),
        }
    }
    fn skip_seps(&mut self) {
        loop {
            match self.peek() {
                Tok::Newline => {
                    self.next();
                }
                Tok::Op(o) if o == ";" => {
                    self.next();
                }
                _ => break,
            }
        }
    }
    fn skip_newlines(&mut self) {
        while matches!(self.peek(), Tok::Newline) {
            self.next();
        }
    }
    fn starts_arg(&self) -> bool {
        match self.peek() {
            Tok::Str(_) | Tok::Num(_) | Tok::Ident(_) | Tok::Const(_) => true,
            Tok::Kw(k) => k == "true" || k == "false" || k == "nil",
            _ => self.is_op("["),
        }
    }

    fn parse_program(&mut self, stops: &[&str]) -> Result<Vec<Stmt>, RubyError> {
        let mut stmts = Vec::new();
        loop {
            self.skip_seps();
            if matches!(self.peek(), Tok::Eof) {
                break;
            }
            if let Tok::Kw(k) = self.peek() {
                if stops.contains(&k.as_str()) {
                    break;
                }
            }
            if let Tok::Op(o) = self.peek() {
                if stops.contains(&o.as_str()) {
                    break;
                }
            }
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, RubyError> {
        if self.is_kw("def") {
            self.next();
            let name = self.expect_ident()?;
            let mut params = Vec::new();
            if self.eat_op("(") {
                if !self.is_op(")") {
                    loop {
                        params.push(self.expect_ident()?);
                        if !self.eat_op(",") {
                            break;
                        }
                    }
                }
                self.expect_op(")")?;
            }
            self.skip_seps();
            let body = self.parse_program(&["end"])?;
            self.expect_kw("end")?;
            return Ok(Stmt::Def { name, params, body });
        }
        if self.is_kw("if") || self.is_kw("unless") {
            return Ok(Stmt::Expr(self.parse_if()?));
        }
        if self.is_kw("while") {
            let line = self.line();
            self.next();
            let cond = self.parse_expr()?;
            self.skip_seps();
            let body = self.parse_program(&["end"])?;
            self.expect_kw("end")?;
            return Ok(Stmt::Expr(Expr::While {
                cond: Box::new(cond),
                body,
                line,
            }));
        }
        let expr = self.parse_expr()?;
        // Statement modifiers: `expr if cond` / `expr unless cond`.
        if self.is_kw("if") || self.is_kw("unless") {
            let line = self.line();
            let unless = self.is_kw("unless");
            self.next();
            let mut cond = self.parse_expr()?;
            if unless {
                cond = Expr::Unary {
                    op: "!".into(),
                    expr: Box::new(cond),
                    line,
                };
            }
            return Ok(Stmt::Expr(Expr::If {
                branches: vec![(cond, vec![Stmt::Expr(expr)])],
                else_body: Vec::new(),
                line,
            }));
        }
        Ok(Stmt::Expr(expr))
    }

    fn parse_if(&mut self) -> Result<Expr, RubyError> {
        let line = self.line();
        let unless = self.is_kw("unless");
        self.next();
        let mut cond = self.parse_expr()?;
        if unless {
            cond = Expr::Unary {
                op: "!".into(),
                expr: Box::new(cond),
                line,
            };
        }
        if self.is_kw("then") {
            self.next();
        }
        self.skip_seps();
        let body = self.parse_program(&["elsif", "else", "end"])?;
        let mut branches = vec![(cond, body)];
        while self.is_kw("elsif") {
            self.next();
            let c = self.parse_expr()?;
            if self.is_kw("then") {
                self.next();
            }
            self.skip_seps();
            let b = self.parse_program(&["elsif", "else", "end"])?;
            branches.push((c, b));
        }
        let mut else_body = Vec::new();
        if self.is_kw("else") {
            self.next();
            self.skip_seps();
            else_body = self.parse_program(&["end"])?;
        }
        self.expect_kw("end")?;
        Ok(Expr::If {
            branches,
            else_body,
            line,
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, RubyError> {
        let lhs = self.parse_or()?;
        let line = self.line();
        for (compound, base) in [("=", ""), ("+=", "+"), ("-=", "-"), ("*=", "*"), ("/=", "/")] {
            if self.is_op(compound) {
                self.next();
                self.skip_newlines();
                let mut rhs = self.parse_expr()?;
                if !base.is_empty() {
                    rhs = match &lhs {
                        Expr::Var(name, _) => Expr::Binary {
                            op: base.into(),
                            left: Box::new(Expr::Var(name.clone(), line)),
                            right: Box::new(rhs),
                            line,
                        },
                        Expr::Call {
                            recv: Some(recv),
                            name,
                            args,
                            block: None,
                            ..
                        } if args.is_empty() => Expr::Binary {
                            op: base.into(),
                            left: Box::new(Expr::Call {
                                recv: Some(recv.clone()),
                                name: name.clone(),
                                args: Vec::new(),
                                block: None,
                                line,
                            }),
                            right: Box::new(rhs),
                            line,
                        },
                        _ => {
                            return Err(RubyError::new(
                                "compound assignment needs a variable or attribute target",
                                line,
                            ))
                        }
                    };
                }
                return match lhs {
                    Expr::Var(name, _) => Ok(Expr::Assign {
                        name,
                        value: Box::new(rhs),
                    }),
                    Expr::Call {
                        recv: Some(recv),
                        name,
                        args,
                        block: None,
                        ..
                    } if args.is_empty() => Ok(Expr::AttrAssign {
                        recv,
                        name,
                        value: Box::new(rhs),
                        line,
                    }),
                    Expr::Index { recv, index, .. } => Ok(Expr::IndexAssign {
                        recv,
                        index,
                        value: Box::new(rhs),
                        line,
                    }),
                    _ => Err(RubyError::new(
                        "left side of assignment is not assignable",
                        line,
                    )),
                };
            }
        }
        Ok(lhs)
    }

    fn parse_or(&mut self) -> Result<Expr, RubyError> {
        let mut left = self.parse_and()?;
        while self.is_op("||") || self.is_kw("or") {
            self.next();
            let line = self.line();
            let right = self.parse_and()?;
            left = Expr::Binary {
                op: "||".into(),
                left: Box::new(left),
                right: Box::new(right),
                line,
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, RubyError> {
        let mut left = self.parse_eq()?;
        while self.is_op("&&") || self.is_kw("and") {
            self.next();
            let line = self.line();
            let right = self.parse_eq()?;
            left = Expr::Binary {
                op: "&&".into(),
                left: Box::new(left),
                right: Box::new(right),
                line,
            };
        }
        Ok(left)
    }

    fn parse_eq(&mut self) -> Result<Expr, RubyError> {
        let mut left = self.parse_cmp()?;
        loop {
            let op = if self.is_op("==") {
                "=="
            } else if self.is_op("!=") {
                "!="
            } else {
                break;
            };
            self.next();
            let line = self.line();
            let right = self.parse_cmp()?;
            left = Expr::Binary {
                op: op.into(),
                left: Box::new(left),
                right: Box::new(right),
                line,
            };
        }
        Ok(left)
    }

    fn parse_cmp(&mut self) -> Result<Expr, RubyError> {
        let mut left = self.parse_add()?;
        loop {
            let op = match self.peek() {
                Tok::Op(o) if ["<", ">", "<=", ">="].contains(&o.as_str()) => o.clone(),
                _ => break,
            };
            self.next();
            let line = self.line();
            let right = self.parse_add()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                line,
            };
        }
        Ok(left)
    }

    fn parse_add(&mut self) -> Result<Expr, RubyError> {
        let mut left = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Tok::Op(o) if o == "+" || o == "-" => o.clone(),
                _ => break,
            };
            self.next();
            let line = self.line();
            let right = self.parse_mul()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                line,
            };
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr, RubyError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Tok::Op(o) if o == "*" || o == "/" || o == "%" => o.clone(),
                _ => break,
            };
            self.next();
            let line = self.line();
            let right = self.parse_unary()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                line,
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, RubyError> {
        let line = self.line();
        if self.is_op("!") || self.is_kw("not") {
            self.next();
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: "!".into(),
                expr: Box::new(expr),
                line,
            });
        }
        if self.eat_op("-") {
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: "-".into(),
                expr: Box::new(expr),
                line,
            });
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, RubyError> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.eat_op(".") || self.eat_op("::") {
                let line = self.line();
                let name = match self.next() {
                    (Tok::Ident(s), _) | (Tok::Const(s), _) | (Tok::Kw(s), _) => s,
                    (t, l) => {
                        return Err(RubyError::new(
                            format!("expected a method name after '.', found {:?}", t),
                            l,
                        ))
                    }
                };
                let (args, block) = if self.is_op("(") {
                    let a = self.parse_args()?;
                    let b = self.parse_optional_block()?;
                    (a, b)
                } else {
                    let b = self.parse_optional_block()?;
                    (Vec::new(), b)
                };
                expr = Expr::Call {
                    recv: Some(Box::new(expr)),
                    name,
                    args,
                    block,
                    line,
                };
            } else if self.is_op("[") {
                let line = self.line();
                self.next();
                self.skip_newlines();
                let index = self.parse_expr()?;
                self.skip_newlines();
                self.expect_op("]")?;
                expr = Expr::Index {
                    recv: Box::new(expr),
                    index: Box::new(index),
                    line,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_args(&mut self) -> Result<Vec<Expr>, RubyError> {
        self.expect_op("(")?;
        let mut args = Vec::new();
        self.skip_newlines();
        if !self.is_op(")") {
            loop {
                self.skip_newlines();
                args.push(self.parse_expr()?);
                self.skip_newlines();
                if !self.eat_op(",") {
                    break;
                }
            }
        }
        self.expect_op(")")?;
        Ok(args)
    }

    fn parse_block_params(&mut self) -> Result<Vec<String>, RubyError> {
        let mut params = Vec::new();
        if self.eat_op("|") {
            loop {
                params.push(self.expect_ident()?);
                if !self.eat_op(",") {
                    break;
                }
            }
            self.expect_op("|")?;
        }
        Ok(params)
    }

    fn parse_optional_block(&mut self) -> Result<Option<Block>, RubyError> {
        if self.eat_kw("do") {
            let params = self.parse_block_params()?;
            self.skip_seps();
            let body = self.parse_program(&["end"])?;
            self.expect_kw("end")?;
            Ok(Some(Block { params, body }))
        } else if self.eat_op("{") {
            let params = self.parse_block_params()?;
            let body = self.parse_program(&["}"])?;
            self.expect_op("}")?;
            Ok(Some(Block { params, body }))
        } else {
            Ok(None)
        }
    }

    fn parse_primary(&mut self) -> Result<Expr, RubyError> {
        let (tok, line) = self.next();
        match tok {
            Tok::Num(n) => Ok(Expr::Num(n)),
            Tok::Str(s) => Ok(Expr::Str(s)),
            Tok::Kw(k) if k == "true" => Ok(Expr::Bool(true)),
            Tok::Kw(k) if k == "false" => Ok(Expr::Bool(false)),
            Tok::Kw(k) if k == "nil" => Ok(Expr::Nil),
            Tok::Kw(k) if k == "return" => {
                if matches!(self.peek(), Tok::Newline | Tok::Eof)
                    || self.is_kw("end")
                    || self.is_kw("else")
                    || self.is_kw("elsif")
                {
                    Ok(Expr::Return(None, line))
                } else {
                    let e = self.parse_expr()?;
                    Ok(Expr::Return(Some(Box::new(e)), line))
                }
            }
            Tok::Kw(k) if k == "break" => Ok(Expr::Break(line)),
            Tok::Kw(k) if k == "next" => Ok(Expr::Next(line)),
            Tok::Kw(k) if k == "if" || k == "unless" => {
                self.pos -= 1;
                self.parse_if()
            }
            Tok::Kw(k) if k == "while" => {
                self.next();
                let cond = self.parse_expr()?;
                self.skip_seps();
                let body = self.parse_program(&["end"])?;
                self.expect_kw("end")?;
                Ok(Expr::While {
                    cond: Box::new(cond),
                    body,
                    line,
                })
            }
            Tok::Const(name) => {
                if self.is_op("(") {
                    let args = self.parse_args()?;
                    let block = self.parse_optional_block()?;
                    Ok(Expr::Call {
                        recv: None,
                        name,
                        args,
                        block,
                        line,
                    })
                } else {
                    Ok(Expr::Const(name, line))
                }
            }
            Tok::Ident(name) => {
                if self.is_op("(") {
                    let args = self.parse_args()?;
                    let block = self.parse_optional_block()?;
                    Ok(Expr::Call {
                        recv: None,
                        name,
                        args,
                        block,
                        line,
                    })
                } else if ["puts", "print", "p", "raise", "require"].contains(&name.as_str())
                    && self.starts_arg()
                {
                    // Command-style call without parentheses: `puts "hello"`.
                    let mut args = vec![self.parse_expr()?];
                    while self.eat_op(",") {
                        args.push(self.parse_expr()?);
                    }
                    Ok(Expr::Call {
                        recv: None,
                        name,
                        args,
                        block: None,
                        line,
                    })
                } else {
                    let block = self.parse_optional_block()?;
                    if block.is_some() {
                        Ok(Expr::Call {
                            recv: None,
                            name,
                            args: Vec::new(),
                            block,
                            line,
                        })
                    } else {
                        Ok(Expr::Var(name, line))
                    }
                }
            }
            Tok::Op(o) if o == "(" => {
                self.skip_newlines();
                let e = self.parse_expr()?;
                self.skip_newlines();
                self.expect_op(")")?;
                Ok(e)
            }
            Tok::Op(o) if o == "[" => {
                let mut items = Vec::new();
                self.skip_newlines();
                if !self.is_op("]") {
                    loop {
                        self.skip_newlines();
                        items.push(self.parse_expr()?);
                        self.skip_newlines();
                        if !self.eat_op(",") {
                            break;
                        }
                    }
                }
                self.expect_op("]")?;
                Ok(Expr::Array(items))
            }
            other => Err(RubyError::new(
                format!("unexpected token {:?}", other),
                line,
            )),
        }
    }
}

// ---------------------------------------------------------------------------
// Host interface
// ---------------------------------------------------------------------------

pub trait Host {
    fn print(&mut self, text: &str);
    fn constant(&mut self, name: &str, line: usize) -> Result<Value, RubyError>;
    fn call_method(
        &mut self,
        handle: u32,
        typename: &str,
        method: &str,
        args: Vec<Value>,
    ) -> Result<Value, RubyError>;
}

// ---------------------------------------------------------------------------
// Interpreter
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Env {
    vars: HashMap<String, Value>,
    parent: Option<Rc<RefCell<Env>>>,
}

impl Env {
    fn new(parent: Option<Rc<RefCell<Env>>>) -> Rc<RefCell<Env>> {
        Rc::new(RefCell::new(Env {
            vars: HashMap::new(),
            parent,
        }))
    }
    fn get(env: &Rc<RefCell<Env>>, name: &str) -> Option<Value> {
        let e = env.borrow();
        if let Some(v) = e.vars.get(name) {
            return Some(v.clone());
        }
        match &e.parent {
            Some(p) => Env::get(p, name),
            None => None,
        }
    }
    fn set(env: &Rc<RefCell<Env>>, name: &str, value: Value) {
        if env.borrow().vars.contains_key(name) {
            env.borrow_mut().vars.insert(name.to_string(), value);
            return;
        }
        let parent = env.borrow().parent.clone();
        if let Some(p) = parent {
            if Env::get(&p, name).is_some() {
                Env::set(&p, name, value);
                return;
            }
        }
        env.borrow_mut().vars.insert(name.to_string(), value);
    }
}

#[derive(Clone)]
struct Function {
    params: Vec<String>,
    body: Vec<Stmt>,
}

enum Flow {
    Normal(Value),
    Return(Value),
    Break,
    Next,
}

enum Control {
    Return(Value),
    Break,
    Next,
}

const MAX_STEPS: usize = 2_000_000;
const MAX_DEPTH: usize = 96;

pub struct Interpreter<'h> {
    host: &'h mut dyn Host,
    env: Rc<RefCell<Env>>,
    funcs: HashMap<String, Function>,
    steps: usize,
    depth: usize,
    control: Option<Control>,
}

impl<'h> Interpreter<'h> {
    pub fn new(host: &'h mut dyn Host) -> Self {
        Self {
            host,
            env: Env::new(None),
            funcs: HashMap::new(),
            steps: 0,
            depth: 0,
            control: None,
        }
    }

    /// Parse only, for syntax checking tools.
    pub fn check_syntax(code: &str) -> Result<(), RubyError> {
        let toks = lex(code)?;
        let mut parser = Parser { toks, pos: 0 };
        parser.parse_program(&[])?;
        Ok(())
    }

    /// Parse and run a script. Returns the value of the last statement.
    pub fn run(&mut self, code: &str) -> Result<Value, RubyError> {
        let toks = lex(code)?;
        let mut parser = Parser { toks, pos: 0 };
        let stmts = parser.parse_program(&[])?;
        if !matches!(parser.peek(), Tok::Eof) {
            return Err(RubyError::new(
                format!("unexpected trailing token {:?}", parser.peek()),
                parser.line(),
            ));
        }
        let mut last = Value::Nil;
        for s in &stmts {
            match self.exec_stmt(s)? {
                Flow::Normal(v) => last = v,
                Flow::Return(v) => {
                    last = v;
                    break;
                }
                Flow::Break | Flow::Next => break,
            }
        }
        Ok(last)
    }

    fn tick(&mut self, line: usize) -> Result<(), RubyError> {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            return Err(RubyError::new(
                "script exceeded the execution step limit (possible infinite loop)",
                line,
            ));
        }
        Ok(())
    }

    fn exec_stmt(&mut self, stmt: &Stmt) -> Result<Flow, RubyError> {
        match stmt {
            Stmt::Def { name, params, body } => {
                self.funcs.insert(
                    name.clone(),
                    Function {
                        params: params.clone(),
                        body: body.clone(),
                    },
                );
                Ok(Flow::Normal(Value::Nil))
            }
            Stmt::Expr(e) => {
                let v = self.eval(e)?;
                match self.control.take() {
                    Some(Control::Return(v)) => Ok(Flow::Return(v)),
                    Some(Control::Break) => Ok(Flow::Break),
                    Some(Control::Next) => Ok(Flow::Next),
                    None => Ok(Flow::Normal(v)),
                }
            }
        }
    }

    fn exec_block(&mut self, body: &[Stmt], env: &Rc<RefCell<Env>>) -> Result<Flow, RubyError> {
        let saved = std::mem::replace(&mut self.env, env.clone());
        let mut last = Value::Nil;
        let mut result = Ok(Flow::Normal(Value::Nil));
        for s in body {
            match self.exec_stmt(s) {
                Ok(Flow::Normal(v)) => last = v,
                Ok(other) => {
                    result = Ok(other);
                    break;
                }
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        self.env = saved;
        match result {
            Ok(Flow::Normal(_)) => Ok(Flow::Normal(last)),
            other => other,
        }
    }

    fn eval_block_call(
        &mut self,
        block: &Block,
        args: Vec<Value>,
        line: usize,
    ) -> Result<Flow, RubyError> {
        if block.params.len() != args.len() {
            return Err(RubyError::new(
                format!(
                    "block expects {} argument(s), got {}",
                    block.params.len(),
                    args.len()
                ),
                line,
            ));
        }
        let env = Env::new(Some(self.env.clone()));
        for (p, a) in block.params.iter().zip(args) {
            env.borrow_mut().vars.insert(p.clone(), a);
        }
        self.exec_block(&block.body, &env)
    }

    fn flow_to_value(&mut self, flow: Flow) -> Value {
        match flow {
            Flow::Normal(v) => v,
            Flow::Return(v) => {
                self.control = Some(Control::Return(v));
                Value::Nil
            }
            Flow::Break => {
                self.control = Some(Control::Break);
                Value::Nil
            }
            Flow::Next => {
                self.control = Some(Control::Next);
                Value::Nil
            }
        }
    }

    fn eval(&mut self, expr: &Expr) -> Result<Value, RubyError> {
        match expr {
            Expr::Num(n) => Ok(Value::Num(*n)),
            Expr::Str(s) => Ok(Value::Str(s.clone())),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Nil => Ok(Value::Nil),
            Expr::Array(items) => {
                let mut out = Vec::new();
                for i in items {
                    out.push(self.eval(i)?);
                }
                Ok(Value::array(out))
            }
            Expr::Var(name, line) => {
                if let Some(v) = Env::get(&self.env, name) {
                    return Ok(v);
                }
                if self.funcs.contains_key(name) {
                    return self.call_function(name, Vec::new(), *line);
                }
                Err(RubyError::new(
                    format!("undefined local variable '{name}'"),
                    *line,
                ))
            }
            Expr::Const(name, line) => self.host.constant(name, *line),
            Expr::Assign { name, value } => {
                let v = self.eval(value)?;
                Env::set(&self.env, name, v.clone());
                Ok(v)
            }
            Expr::AttrAssign {
                recv,
                name,
                value,
                line,
            } => {
                let r = self.eval(recv)?;
                let v = self.eval(value)?;
                self.dispatch_method(r, &format!("{name}="), vec![v], None, *line)
            }
            Expr::IndexAssign {
                recv,
                index,
                value,
                line,
            } => {
                let r = self.eval(recv)?;
                let i = self.eval(index)?;
                let v = self.eval(value)?;
                self.dispatch_method(r, "[]=", vec![i, v], None, *line)
            }
            Expr::Index { recv, index, line } => {
                let r = self.eval(recv)?;
                let i = self.eval(index)?;
                self.dispatch_method(r, "[]", vec![i], None, *line)
            }
            Expr::Unary { op, expr, line } => {
                let v = self.eval(expr)?;
                if op == "!" {
                    Ok(Value::Bool(!v.truthy()))
                } else {
                    Ok(Value::Num(-v.as_num(*line)?))
                }
            }
            Expr::Binary {
                op,
                left,
                right,
                line,
            } => {
                if op == "&&" {
                    let l = self.eval(left)?;
                    return if l.truthy() { self.eval(right) } else { Ok(l) };
                }
                if op == "||" {
                    let l = self.eval(left)?;
                    return if l.truthy() { Ok(l) } else { self.eval(right) };
                }
                let l = self.eval(left)?;
                let r = self.eval(right)?;
                self.tick(*line)?;
                binary_op(op, l, r, *line)
            }
            Expr::Call {
                recv,
                name,
                args,
                block,
                line,
            } => {
                let mut argv = Vec::new();
                for a in args {
                    argv.push(self.eval(a)?);
                }
                match recv {
                    Some(r) => {
                        let rv = self.eval(r)?;
                        self.dispatch_method(rv, name, argv, block.as_ref(), *line)
                    }
                    None => {
                        if argv.is_empty() && block.is_none() {
                            if let Some(v) = Env::get(&self.env, name) {
                                return Ok(v);
                            }
                        }
                        if self.funcs.contains_key(name) {
                            return self.call_function(name, argv, *line);
                        }
                        match name.as_str() {
                            "puts" | "print" | "p" => {
                                let mut text = String::new();
                                for (i, a) in argv.iter().enumerate() {
                                    if i > 0 {
                                        if name == "puts" {
                                            text.push('\n');
                                        } else {
                                            text.push(' ');
                                        }
                                    }
                                    if let Value::Array(items) = a {
                                        if name == "puts" {
                                            let lines: Vec<String> = items
                                                .borrow()
                                                .iter()
                                                .map(|v| v.to_display())
                                                .collect();
                                            text.push_str(&lines.join("\n"));
                                        } else {
                                            text.push_str(&a.to_display());
                                        }
                                    } else if name == "p" {
                                        text.push_str(&a.inspect());
                                    } else {
                                        text.push_str(&a.to_display());
                                    }
                                }
                                if name != "print" {
                                    text.push('\n');
                                }
                                self.host.print(&text);
                                Ok(Value::Nil)
                            }
                            "raise" => {
                                let msg = argv
                                    .iter()
                                    .map(|v| v.to_display())
                                    .collect::<Vec<_>>()
                                    .join(" ");
                                Err(RubyError::new(
                                    if msg.is_empty() {
                                        "script raised an error".to_string()
                                    } else {
                                        msg
                                    },
                                    *line,
                                ))
                            }
                            "require" | "require_relative" | "load" => Err(RubyError::new(
                                "require/load is disabled in the sandboxed script runtime",
                                *line,
                            )),
                            other => Err(RubyError::new(
                                format!("undefined method or variable '{other}'"),
                                *line,
                            )),
                        }
                    }
                }
            }
            Expr::If {
                branches,
                else_body,
                line,
            } => {
                for (cond, body) in branches {
                    if self.eval(cond)?.truthy() {
                        let flow = self.exec_block(body, &self.env.clone())?;
                        return Ok(self.flow_to_value(flow));
                    }
                }
                let flow = self.exec_block(else_body, &self.env.clone())?;
                if let Flow::Return(_) | Flow::Break | Flow::Next = flow {
                    let _ = line;
                }
                Ok(self.flow_to_value(flow))
            }
            Expr::While { cond, body, line } => {
                loop {
                    self.tick(*line)?;
                    if !self.eval(cond)?.truthy() {
                        break;
                    }
                    match self.exec_block(body, &self.env.clone())? {
                        Flow::Normal(_) | Flow::Next => {}
                        Flow::Break => break,
                        Flow::Return(v) => {
                            self.control = Some(Control::Return(v));
                            break;
                        }
                    }
                }
                Ok(Value::Nil)
            }
            Expr::Return(value, line) => {
                let v = match value {
                    Some(e) => self.eval(e)?,
                    None => Value::Nil,
                };
                let _ = line;
                self.control = Some(Control::Return(v.clone()));
                Ok(v)
            }
            Expr::Break(line) => {
                let _ = line;
                self.control = Some(Control::Break);
                Ok(Value::Nil)
            }
            Expr::Next(line) => {
                let _ = line;
                self.control = Some(Control::Next);
                Ok(Value::Nil)
            }
        }
    }

    fn call_function(
        &mut self,
        name: &str,
        args: Vec<Value>,
        line: usize,
    ) -> Result<Value, RubyError> {
        let f = self
            .funcs
            .get(name)
            .cloned()
            .ok_or_else(|| RubyError::new(format!("undefined method '{name}'"), line))?;
        if f.params.len() != args.len() {
            return Err(RubyError::new(
                format!(
                    "method '{name}' expects {} argument(s), got {}",
                    f.params.len(),
                    args.len()
                ),
                line,
            ));
        }
        if self.depth >= MAX_DEPTH {
            return Err(RubyError::new("maximum call depth exceeded", line));
        }
        self.depth += 1;
        let env = Env::new(None);
        for (p, a) in f.params.iter().zip(args) {
            env.borrow_mut().vars.insert(p.clone(), a);
        }
        let flow = self.exec_block(&f.body, &env);
        self.depth -= 1;
        self.control = None;
        match flow {
            Ok(Flow::Normal(v)) | Ok(Flow::Return(v)) => Ok(v),
            Ok(Flow::Break) | Ok(Flow::Next) => {
                Err(RubyError::new("break/next outside of a loop", line))
            }
            Err(e) => Err(e),
        }
    }

    fn dispatch_method(
        &mut self,
        recv: Value,
        name: &str,
        args: Vec<Value>,
        block: Option<&Block>,
        line: usize,
    ) -> Result<Value, RubyError> {
        self.tick(line)?;
        match recv {
            Value::Array(items) => return self.array_method(items, name, args, block, line),
            Value::Str(s) => return string_method(&s, name, &args, line),
            Value::Num(n) => return number_method(n, name, &args, line),
            Value::Host(handle, typename) => {
                if block.is_some() {
                    return Err(RubyError::new(
                        format!(
                            "blocks are not supported on {}#{} in this runtime (use .to_a.each)",
                            typename, name
                        ),
                        line,
                    ));
                }
                return self.host.call_method(handle, &typename, name, args);
            }
            Value::Bool(_) | Value::Nil => {}
        }
        match name {
            "to_s" => Ok(Value::Str(recv.to_display())),
            "inspect" => Ok(Value::Str(recv.inspect())),
            "nil?" => Ok(Value::Bool(matches!(recv, Value::Nil))),
            "class" => Ok(Value::Str(recv.type_name())),
            "==" => Ok(Value::Bool(values_equal(
                &recv,
                args.first().unwrap_or(&Value::Nil),
            ))),
            "!=" => Ok(Value::Bool(!values_equal(
                &recv,
                args.first().unwrap_or(&Value::Nil),
            ))),
            _ => Err(RubyError::new(
                format!("undefined method '{}' for {}", name, recv.type_name()),
                line,
            )),
        }
    }

    fn array_method(
        &mut self,
        items: Rc<RefCell<Vec<Value>>>,
        name: &str,
        args: Vec<Value>,
        block: Option<&Block>,
        line: usize,
    ) -> Result<Value, RubyError> {
        match name {
            "each" => {
                let b = block.ok_or_else(|| RubyError::new("each requires a block", line))?;
                let snapshot = items.borrow().clone();
                for item in snapshot {
                    self.tick(line)?;
                    match self.eval_block_call(b, vec![item], line)? {
                        Flow::Normal(_) | Flow::Next => {}
                        Flow::Break => break,
                        Flow::Return(v) => {
                            self.control = Some(Control::Return(v));
                            break;
                        }
                    }
                }
                Ok(Value::Array(items))
            }
            "map" | "collect" => {
                let b = block.ok_or_else(|| RubyError::new("map requires a block", line))?;
                let snapshot = items.borrow().clone();
                let mut out = Vec::new();
                for item in snapshot {
                    match self.eval_block_call(b, vec![item], line)? {
                        Flow::Normal(v) => out.push(v),
                        Flow::Next => out.push(Value::Nil),
                        Flow::Break => break,
                        Flow::Return(v) => {
                            self.control = Some(Control::Return(v));
                            break;
                        }
                    }
                }
                Ok(Value::array(out))
            }
            "select" => {
                let b = block.ok_or_else(|| RubyError::new("select requires a block", line))?;
                let snapshot = items.borrow().clone();
                let mut out = Vec::new();
                for item in snapshot {
                    match self.eval_block_call(b, vec![item.clone()], line)? {
                        Flow::Normal(v) if v.truthy() => out.push(item),
                        _ => {}
                    }
                }
                Ok(Value::array(out))
            }
            "length" | "size" | "count" => Ok(Value::Num(items.borrow().len() as f64)),
            "empty?" => Ok(Value::Bool(items.borrow().is_empty())),
            "first" => Ok(items.borrow().first().cloned().unwrap_or(Value::Nil)),
            "last" => Ok(items.borrow().last().cloned().unwrap_or(Value::Nil)),
            "push" | "<<" => {
                for a in args {
                    items.borrow_mut().push(a);
                }
                Ok(Value::Array(items))
            }
            "join" => {
                let sep = match args.first() {
                    Some(Value::Str(s)) => s.clone(),
                    _ => String::new(),
                };
                let parts: Vec<String> = items.borrow().iter().map(|v| v.to_display()).collect();
                Ok(Value::Str(parts.join(&sep)))
            }
            "include?" => {
                let target = args.first().unwrap_or(&Value::Nil);
                Ok(Value::Bool(
                    items.borrow().iter().any(|v| values_equal(v, target)),
                ))
            }
            "[]" => {
                let idx = args
                    .first()
                    .map(|v| v.as_num(line))
                    .unwrap_or(Ok(0.0))? as isize;
                let borrow = items.borrow();
                let len = borrow.len() as isize;
                let real = if idx < 0 { len + idx } else { idx };
                if real < 0 || real >= len {
                    Ok(Value::Nil)
                } else {
                    Ok(borrow[real as usize].clone())
                }
            }
            "[]=" => {
                let idx = args
                    .first()
                    .map(|v| v.as_num(line))
                    .unwrap_or(Ok(0.0))? as isize;
                let val = args.get(1).cloned().unwrap_or(Value::Nil);
                let mut borrow = items.borrow_mut();
                let len = borrow.len() as isize;
                let real = if idx < 0 { len + idx } else { idx };
                if real >= 0 && real < len {
                    borrow[real as usize] = val;
                } else if real >= 0 {
                    while (borrow.len() as isize) < real {
                        borrow.push(Value::Nil);
                    }
                    borrow.push(val);
                }
                Ok(Value::Nil)
            }
            "to_a" => Ok(Value::Array(items)),
            "to_s" => Ok(Value::Str(Value::Array(items).to_display())),
            _ => Err(RubyError::new(
                format!("undefined method '{name}' for Array"),
                line,
            )),
        }
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Nil, Value::Nil) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Num(x), Value::Num(y)) => (x - y).abs() < 1e-12,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Host(h1, t1), Value::Host(h2, t2)) => h1 == h2 && t1 == t2,
        _ => false,
    }
}

fn binary_op(op: &str, l: Value, r: Value, line: usize) -> Result<Value, RubyError> {
    if op == "==" {
        return Ok(Value::Bool(values_equal(&l, &r)));
    }
    if op == "!=" {
        return Ok(Value::Bool(!values_equal(&l, &r)));
    }
    if let Value::Array(a) = &l {
        if op == "+" {
            let mut v = a.borrow().clone();
            match &r {
                Value::Array(b) => v.extend(b.borrow().iter().cloned()),
                other => v.push(other.clone()),
            }
            return Ok(Value::array(v));
        }
    }
    match (op, &l, &r) {
        ("+", Value::Str(a), _) => Ok(Value::Str(format!("{}{}", a, r.to_display()))),
        ("+", Value::Num(a), Value::Num(b)) => Ok(Value::Num(a + b)),
        ("-", Value::Num(a), Value::Num(b)) => Ok(Value::Num(a - b)),
        ("*", Value::Num(a), Value::Num(b)) => Ok(Value::Num(a * b)),
        ("*", Value::Str(a), Value::Num(b)) => Ok(Value::Str(a.repeat(b.max(0.0) as usize))),
        ("/", Value::Num(a), Value::Num(b)) => {
            if *b == 0.0 {
                Err(RubyError::new("division by zero", line))
            } else {
                Ok(Value::Num(a / b))
            }
        }
        ("%", Value::Num(a), Value::Num(b)) => {
            if *b == 0.0 {
                Err(RubyError::new("division by zero", line))
            } else {
                Ok(Value::Num(a % b))
            }
        }
        ("<", Value::Num(a), Value::Num(b)) => Ok(Value::Bool(a < b)),
        (">", Value::Num(a), Value::Num(b)) => Ok(Value::Bool(a > b)),
        ("<=", Value::Num(a), Value::Num(b)) => Ok(Value::Bool(a <= b)),
        (">=", Value::Num(a), Value::Num(b)) => Ok(Value::Bool(a >= b)),
        ("<", Value::Str(a), Value::Str(b)) => Ok(Value::Bool(a < b)),
        (">", Value::Str(a), Value::Str(b)) => Ok(Value::Bool(a > b)),
        _ => Err(RubyError::new(
            format!(
                "unsupported operation: {} {} {}",
                l.type_name(),
                op,
                r.type_name()
            ),
            line,
        )),
    }
}

fn string_method(s: &str, name: &str, args: &[Value], line: usize) -> Result<Value, RubyError> {
    match name {
        "length" | "size" => Ok(Value::Num(s.chars().count() as f64)),
        "empty?" => Ok(Value::Bool(s.is_empty())),
        "upcase" => Ok(Value::Str(s.to_uppercase())),
        "downcase" => Ok(Value::Str(s.to_lowercase())),
        "strip" => Ok(Value::Str(s.trim().to_string())),
        "to_f" => Ok(Value::Num(s.trim().parse::<f64>().unwrap_or(0.0))),
        "to_i" => Ok(Value::Num(
            s.trim().parse::<f64>().unwrap_or(0.0).trunc(),
        )),
        "to_s" | "to_str" => Ok(Value::Str(s.to_string())),
        "include?" => {
            let needle = args
                .first()
                .ok_or_else(|| RubyError::new("include? needs a string", line))?
                .as_str(line)?;
            Ok(Value::Bool(s.contains(&needle)))
        }
        "split" => {
            let sep = match args.first() {
                Some(Value::Str(x)) => x.clone(),
                _ => " ".to_string(),
            };
            let parts: Vec<Value> = if sep == " " {
                s.split_whitespace()
                    .map(|p| Value::Str(p.to_string()))
                    .collect()
            } else {
                s.split(&sep).map(|p| Value::Str(p.to_string())).collect()
            };
            Ok(Value::array(parts))
        }
        "start_with?" => {
            let needle = args
                .first()
                .ok_or_else(|| RubyError::new("start_with? needs a string", line))?
                .as_str(line)?;
            Ok(Value::Bool(s.starts_with(&needle)))
        }
        "+" => {
            let rhs = args.first().map(|v| v.to_display()).unwrap_or_default();
            Ok(Value::Str(format!("{s}{rhs}")))
        }
        _ => Err(RubyError::new(
            format!("undefined method '{name}' for String"),
            line,
        )),
    }
}

fn number_method(n: f64, name: &str, _args: &[Value], line: usize) -> Result<Value, RubyError> {
    match name {
        "to_s" => Ok(Value::Str(Value::Num(n).to_display())),
        "to_f" => Ok(Value::Num(n)),
        "to_i" | "floor" => Ok(Value::Num(n.floor())),
        "ceil" => Ok(Value::Num(n.ceil())),
        "round" => Ok(Value::Num(n.round())),
        "abs" => Ok(Value::Num(n.abs())),
        "zero?" => Ok(Value::Bool(n == 0.0)),
        _ => Err(RubyError::new(
            format!("undefined method '{name}' for Float"),
            line,
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestHost {
        out: String,
        calls: Rc<RefCell<Vec<String>>>,
    }
    impl Host for TestHost {
        fn print(&mut self, text: &str) {
            self.out.push_str(text);
        }
        fn constant(&mut self, name: &str, line: usize) -> Result<Value, RubyError> {
            if name == "Sketchup" {
                Ok(Value::host(1, "Sketchup"))
            } else {
                Err(RubyError::new(format!("unknown constant {name}"), line))
            }
        }
        fn call_method(
            &mut self,
            handle: u32,
            _typename: &str,
            method: &str,
            args: Vec<Value>,
        ) -> Result<Value, RubyError> {
            self.calls
                .borrow_mut()
                .push(format!("{handle}.{method}({:?})", args.len()));
            if method == "active_model" {
                Ok(Value::host(2, "Sketchup::Model"))
            } else {
                Ok(Value::Nil)
            }
        }
    }

    fn run(code: &str) -> (Result<Value, RubyError>, String, Vec<String>) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut host = TestHost {
            out: String::new(),
            calls: calls.clone(),
        };
        let res = {
            let mut interp = Interpreter::new(&mut host);
            interp.run(code)
        };
        let out = host.out.clone();
        let c = calls.borrow().clone();
        (res, out, c)
    }

    #[test]
    fn arithmetic_and_loops() {
        let (r, out, _) = run("x = 0\nwhile x < 5\n x = x + 2\n puts x\nend\nx");
        assert_eq!(r.unwrap().to_display(), "6");
        assert_eq!(out, "2\n4\n6\n");
    }

    #[test]
    fn functions_returns_and_arrays() {
        let (r, out, _) = run(
            "def twice(n)\n return n * 2\nend\na = [1, 2, 3]\na.each do |v|\n puts twice(v)\nend\na.length",
        );
        assert_eq!(r.unwrap().to_display(), "3");
        assert_eq!(out, "2\n4\n6\n");
    }

    #[test]
    fn return_from_if_inside_function() {
        let (r, out, _) = run("def sign(n)\n if n < 0\n  return -1\n end\n 1\nend\nputs sign(-3)\nputs sign(3)");
        assert_eq!(out, "-1\n1\n");
        assert!(r.is_ok());
    }

    #[test]
    fn host_calls_attributes_and_puts_without_parens() {
        let (r, out, calls) =
            run("m = Sketchup.active_model\nm.title = \"Hi\"\nputs \"ok\" if true\nputs \"done\"");
        assert!(r.is_ok(), "{:?}", r.err());
        assert_eq!(out, "ok\ndone\n");
        assert!(calls.iter().any(|c| c.contains("title=")));
    }

    #[test]
    fn infinite_loop_is_stopped() {
        let (r, _, _) = run("while true\n x = 1\nend");
        assert!(r.is_err());
        assert!(r.unwrap_err().message.contains("step limit"));
    }

    #[test]
    fn syntax_errors_report_line() {
        let e = Interpreter::check_syntax("x = 1\ny = (\n").unwrap_err();
        assert!(e.line >= 1);
    }
}
