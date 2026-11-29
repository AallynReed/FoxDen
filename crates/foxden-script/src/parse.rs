//! Tokenizer and parser for the expression language.

use crate::{MAX_DEPTH, MAX_EXPR_CHARS};

pub(crate) type PResult<T> = Result<T, (usize, String)>;

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f32),
    Col([f32; 3]),
    Str(String),
    Ident(String),
    Op(&'static str),
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BOp {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

impl BOp {
    pub(crate) fn symbol(self) -> &'static str {
        match self {
            BOp::Or => "||",
            BOp::And => "&&",
            BOp::Eq => "==",
            BOp::Ne => "!=",
            BOp::Lt => "<",
            BOp::Le => "<=",
            BOp::Gt => ">",
            BOp::Ge => ">=",
            BOp::Add => "+",
            BOp::Sub => "-",
            BOp::Mul => "*",
            BOp::Div => "/",
            BOp::Mod => "%",
        }
    }

    fn from(s: &str) -> Option<(BOp, u8)> {
        Some(match s {
            "||" => (BOp::Or, 1),
            "&&" => (BOp::And, 2),
            "==" => (BOp::Eq, 3),
            "!=" => (BOp::Ne, 3),
            "<" => (BOp::Lt, 4),
            "<=" => (BOp::Le, 4),
            ">" => (BOp::Gt, 4),
            ">=" => (BOp::Ge, 4),
            "+" => (BOp::Add, 5),
            "-" => (BOp::Sub, 5),
            "*" => (BOp::Mul, 6),
            "/" => (BOp::Div, 6),
            "%" => (BOp::Mod, 6),
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Node {
    Num(f32),
    Col([f32; 3]),
    Str(String),
    Ident(String),
    Call(String, Vec<Expr>),
    Unary(UOp, Box<Expr>),
    Binary(BOp, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
}

/// `pos` is the char offset of the node; for operators, of the operator itself.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Expr {
    pub node: Node,
    pub pos: usize,
}

impl Expr {
    /// Every plain identifier the expression reads.
    pub(crate) fn idents(&self, out: &mut Vec<String>) {
        match &self.node {
            Node::Ident(n) => out.push(n.clone()),
            Node::Call(_, a) => a.iter().for_each(|e| e.idents(out)),
            Node::Unary(_, a) => a.idents(out),
            Node::Binary(_, a, b) => {
                a.idents(out);
                b.idents(out);
            }
            Node::Cond(a, b, c) => {
                a.idents(out);
                b.idents(out);
                c.idents(out);
            }
            _ => {}
        }
    }
}

pub(crate) fn hex_color(s: &str) -> Option<[f32; 3]> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([
        ((v >> 16) & 255) as f32 / 255.0,
        ((v >> 8) & 255) as f32 / 255.0,
        (v & 255) as f32 / 255.0,
    ])
}

fn lex(src: &[char]) -> PResult<Vec<(Tok, usize)>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < src.len() {
        let c = src[i];
        let start = i;
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && src.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            while i < src.len() && (src[i].is_ascii_digit() || src[i] == '.') {
                i += 1;
            }
            if i < src.len() && (src[i] == 'e' || src[i] == 'E') {
                let mut j = i + 1;
                if j < src.len() && (src[j] == '+' || src[j] == '-') {
                    j += 1;
                }
                if j < src.len() && src[j].is_ascii_digit() {
                    i = j;
                    while i < src.len() && src[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            if i < src.len() && (src[i].is_alphanumeric() || src[i] == '_') {
                return Err((i, "unexpected character after number".into()));
            }
            let text: String = src[start..i].iter().collect();
            let v: f32 = text
                .parse()
                .map_err(|_| (start, format!("bad number `{text}`")))?;
            if !v.is_finite() {
                return Err((start, format!("number `{text}` is too large")));
            }
            out.push((Tok::Num(v), start));
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            while i < src.len() && (src[i].is_ascii_alphanumeric() || src[i] == '_') {
                i += 1;
            }
            out.push((Tok::Ident(src[start..i].iter().collect()), start));
            continue;
        }
        if c == '#' {
            i += 1;
            while i < src.len() && src[i].is_ascii_alphanumeric() {
                i += 1;
            }
            let text: String = src[start..i].iter().collect();
            let col = hex_color(&text)
                .ok_or_else(|| (start, format!("bad colour `{text}`, write #rrggbb")))?;
            out.push((Tok::Col(col), start));
            continue;
        }
        if c == '"' || c == '\'' {
            i += 1;
            while i < src.len() && src[i] != c {
                i += 1;
            }
            if i >= src.len() {
                return Err((start, "unterminated text".into()));
            }
            out.push((Tok::Str(src[start + 1..i].iter().collect()), start));
            i += 1;
            continue;
        }
        let two: String = src[i..(i + 2).min(src.len())].iter().collect();
        let op: &'static str = match two.as_str() {
            "<=" => "<=",
            ">=" => ">=",
            "==" => "==",
            "!=" => "!=",
            "&&" => "&&",
            "||" => "||",
            _ => match c {
                '+' => "+",
                '-' => "-",
                '*' => "*",
                '/' => "/",
                '%' => "%",
                '<' => "<",
                '>' => ">",
                '!' => "!",
                '?' => "?",
                ':' => ":",
                '(' => "(",
                ')' => ")",
                ',' => ",",
                '=' => return Err((i, "use == to compare".into())),
                '&' => return Err((i, "use && for and".into())),
                '|' => return Err((i, "use || for or".into())),
                '^' => return Err((i, "there is no ^ operator, use pow(a, b)".into())),
                _ => return Err((i, format!("unexpected character `{c}`"))),
            },
        };
        i += op.len();
        out.push((Tok::Op(op), start));
    }
    out.push((Tok::End, src.len()));
    Ok(out)
}

struct Parser {
    toks: Vec<(Tok, usize)>,
    at: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> &Tok {
        self.toks.get(self.at).map(|t| &t.0).unwrap_or(&Tok::End)
    }

    fn pos(&self) -> usize {
        self.toks.get(self.at).map(|t| t.1).unwrap_or(0)
    }

    fn bump(&mut self) -> Tok {
        let t = self.peek().clone();
        if self.at < self.toks.len() {
            self.at += 1;
        }
        t
    }

    fn is_op(&self, op: &str) -> bool {
        matches!(self.peek(), Tok::Op(o) if *o == op)
    }

    fn expect(&mut self, op: &str) -> PResult<()> {
        if self.is_op(op) {
            self.bump();
            Ok(())
        } else {
            Err((self.pos(), format!("expected `{op}`")))
        }
    }

    fn enter(&mut self) -> PResult<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            Err((self.pos(), format!("expression nested deeper than {MAX_DEPTH} levels")))
        } else {
            Ok(())
        }
    }

    fn expr(&mut self) -> PResult<Expr> {
        self.enter()?;
        let cond = self.binary(1)?;
        let e = if self.is_op("?") {
            let pos = self.pos();
            self.bump();
            let a = self.expr()?;
            self.expect(":")?;
            let b = self.expr()?;
            Expr { node: Node::Cond(Box::new(cond), Box::new(a), Box::new(b)), pos }
        } else {
            cond
        };
        self.depth -= 1;
        Ok(e)
    }

    fn binary(&mut self, min: u8) -> PResult<Expr> {
        let mut left = self.unary()?;
        while let Tok::Op(o) = self.peek() {
            let Some((op, prec)) = BOp::from(o) else { break };
            if prec < min {
                break;
            }
            let pos = self.pos();
            self.bump();
            self.enter()?;
            let right = self.binary(prec + 1)?;
            self.depth -= 1;
            left = Expr { node: Node::Binary(op, Box::new(left), Box::new(right)), pos };
        }
        Ok(left)
    }

    fn unary(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        let op = if self.is_op("-") {
            Some(UOp::Neg)
        } else if self.is_op("!") {
            Some(UOp::Not)
        } else if self.is_op("+") {
            self.bump();
            self.enter()?;
            let e = self.unary()?;
            self.depth -= 1;
            return Ok(e);
        } else {
            None
        };
        let Some(op) = op else { return self.primary() };
        self.bump();
        self.enter()?;
        let a = self.unary()?;
        self.depth -= 1;
        if let (UOp::Neg, Node::Num(v)) = (op, &a.node) {
            return Ok(Expr { node: Node::Num(-v), pos });
        }
        Ok(Expr { node: Node::Unary(op, Box::new(a)), pos })
    }

    fn primary(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        match self.bump() {
            Tok::Num(v) => Ok(Expr { node: Node::Num(v), pos }),
            Tok::Col(c) => Ok(Expr { node: Node::Col(c), pos }),
            Tok::Str(s) => Ok(Expr { node: Node::Str(s), pos }),
            Tok::Ident(name) => {
                if !self.is_op("(") {
                    return Ok(Expr { node: Node::Ident(name), pos });
                }
                self.bump();
                let mut args = Vec::new();
                if !self.is_op(")") {
                    loop {
                        args.push(self.expr()?);
                        if args.len() > crate::MAX_ARGS {
                            return Err((pos, format!("too many arguments to {name}()")));
                        }
                        if self.is_op(",") {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                }
                self.expect(")")?;
                Ok(Expr { node: Node::Call(name, args), pos })
            }
            Tok::Op("(") => {
                let e = self.expr()?;
                self.expect(")")?;
                Ok(e)
            }
            Tok::End => Err((pos, "expression ends too early".into())),
            Tok::Op(o) => Err((pos, format!("unexpected `{o}`"))),
        }
    }
}

pub(crate) fn parse(src: &str) -> PResult<Expr> {
    let chars: Vec<char> = src.chars().collect();
    if chars.len() > MAX_EXPR_CHARS {
        return Err((0, format!("expression is longer than {MAX_EXPR_CHARS} characters")));
    }
    if chars.iter().all(|c| c.is_whitespace()) {
        return Err((0, "empty expression".into()));
    }
    let toks = lex(&chars)?;
    let mut p = Parser { toks, at: 0, depth: 0 };
    let e = p.expr()?;
    match p.peek() {
        Tok::End => Ok(e),
        _ => Err((p.pos(), "unexpected text after the expression".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(e: &Expr) -> String {
        match &e.node {
            Node::Num(v) => format!("{v}"),
            Node::Col(c) => format!("#{:?}", c),
            Node::Str(s) => format!("'{s}'"),
            Node::Ident(n) => n.clone(),
            Node::Call(n, a) => {
                format!("{n}({})", a.iter().map(show).collect::<Vec<_>>().join(","))
            }
            Node::Unary(UOp::Neg, a) => format!("(-{})", show(a)),
            Node::Unary(UOp::Not, a) => format!("(!{})", show(a)),
            Node::Binary(op, a, b) => format!("({} {} {})", show(a), op.symbol(), show(b)),
            Node::Cond(a, b, c) => format!("({} ? {} : {})", show(a), show(b), show(c)),
        }
    }

    fn p(s: &str) -> String {
        show(&parse(s).unwrap())
    }

    #[test]
    fn precedence() {
        assert_eq!(p("1 + 2 * 3"), "(1 + (2 * 3))");
        assert_eq!(p("1 - 2 - 3"), "((1 - 2) - 3)");
        assert_eq!(p("a < b && c || d"), "(((a < b) && c) || d)");
        assert_eq!(p("a == b + 1"), "(a == (b + 1))");
        assert_eq!(p("-x * y"), "((-x) * y)");
        assert_eq!(p("!a && b"), "((!a) && b)");
        assert_eq!(p("a ? b : c ? d : e"), "(a ? b : (c ? d : e))");
        assert_eq!(p("x > 0.5 ? 1 : 0"), "((x > 0.5) ? 1 : 0)");
        assert_eq!(p("(1 + 2) * 3"), "((1 + 2) * 3)");
        assert_eq!(p("10 % 3 / 2"), "((10 % 3) / 2)");
        assert_eq!(p("-2"), "-2");
        assert_eq!(p("sin(t * 2, 'W')"), "sin((t * 2),'W')");
        assert_eq!(p("1e3 + .5"), "(1000 + 0.5)");
    }

    #[test]
    fn errors_have_positions() {
        assert_eq!(parse("1 +").unwrap_err().0, 3);
        assert_eq!(parse("a = b").unwrap_err().0, 2);
        assert_eq!(parse("sin(1").unwrap_err().0, 5);
        assert_eq!(parse("#12345").unwrap_err().0, 0);
        assert_eq!(parse("1 2").unwrap_err().0, 2);
        assert_eq!(parse("'abc").unwrap_err().0, 0);
        assert_eq!(parse("ü + @").unwrap_err().0, 0);
        assert_eq!(parse("x + @").unwrap_err().0, 4);
        assert!(parse("").is_err());
        assert!(parse("2 ^ 3").unwrap_err().1.contains("pow"));
    }

    #[test]
    fn depth_cap() {
        let ok = format!("{}1{}", "(".repeat(20), ")".repeat(20));
        assert!(parse(&ok).is_ok());
        let deep = format!("{}1{}", "(".repeat(40), ")".repeat(40));
        assert!(parse(&deep).unwrap_err().1.contains("nested"));
        assert!(parse(&"-".repeat(200)).is_err());
        assert!(parse(&"!".repeat(500)).is_err());
        let long = vec!["1"; 400].join("+");
        assert!(parse(&long).is_ok());
        assert!(parse(&"1+".repeat(600)).unwrap_err().1.contains("longer"));
    }
}
