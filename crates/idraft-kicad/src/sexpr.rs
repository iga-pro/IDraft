//! S-expression reader for KiCad files.
//!
//! KiCad files are one top-level list of atoms (`symbol`, `-1.27`, `yes`),
//! double-quoted strings with backslash escapes and nested lists.

use std::fmt;

/// Where a node starts in the text (1-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pos {
    pub line: u32,
    pub col: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Sexpr {
    List(Vec<Sexpr>, Pos),
    Atom(String, Pos),
    Str(String, Pos),
}

/// Deepest list nesting accepted. Real KiCad files stay under 20.
pub const MAX_DEPTH: usize = 256;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub struct ParseError {
    pub pos: Pos,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}, column {}: {}",
            self.pos.line, self.pos.col, self.message
        )
    }
}

impl Sexpr {
    pub fn pos(&self) -> Pos {
        match self {
            Sexpr::List(_, p) | Sexpr::Atom(_, p) | Sexpr::Str(_, p) => *p,
        }
    }

    /// The first atom of a list (`symbol` in `(symbol "R" …)`).
    pub fn head(&self) -> Option<&str> {
        match self.items().first() {
            Some(Sexpr::Atom(a, _)) => Some(a),
            _ => None,
        }
    }

    /// Children of a list; empty for atoms and strings.
    pub fn items(&self) -> &[Sexpr] {
        match self {
            Sexpr::List(items, _) => items,
            _ => &[],
        }
    }

    /// The first child list whose head is `head`.
    pub fn find(&self, head: &str) -> Option<&Sexpr> {
        self.items().iter().find(|i| i.head() == Some(head))
    }

    /// Every child list whose head is `head`.
    pub fn find_all<'a>(&'a self, head: &'a str) -> impl Iterator<Item = &'a Sexpr> + 'a {
        self.items().iter().filter(move |i| i.head() == Some(head))
    }

    /// Text of an atom or string (`None` for lists).
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Sexpr::Atom(s, _) | Sexpr::Str(s, _) => Some(s),
            Sexpr::List(..) => None,
        }
    }

    /// Text of child `i` if it is an atom or a string.
    pub fn str_at(&self, i: usize) -> Option<&str> {
        self.items().get(i).and_then(Sexpr::as_str)
    }

    /// Child `i` as a number, if it is an atom that parses as one.
    pub fn f64_at(&self, i: usize) -> Option<f64> {
        match self.items().get(i) {
            Some(Sexpr::Atom(a, _)) => a.parse().ok(),
            _ => None,
        }
    }
}

/// Parses text holding exactly one top-level list.
pub fn parse(text: &str) -> Result<Sexpr, ParseError> {
    let mut r = Reader {
        bytes: text.as_bytes(),
        i: 0,
        line: 1,
        col: 1,
    };
    r.skip_ws();
    if r.peek().is_none() {
        return Err(r.error("empty file"));
    }
    if r.peek() != Some(b'(') {
        return Err(r.error("expected `(` at the start of the file"));
    }
    let root = r.node()?;
    r.skip_ws();
    if r.peek().is_some() {
        return Err(r.error("unexpected text after the end of the file's list"));
    }
    Ok(root)
}

struct Reader<'a> {
    bytes: &'a [u8],
    i: usize,
    line: u32,
    col: u32,
}

impl Reader<'_> {
    fn pos(&self) -> Pos {
        Pos {
            line: self.line,
            col: self.col,
        }
    }

    fn error(&self, message: &str) -> ParseError {
        ParseError {
            pos: self.pos(),
            message: message.to_string(),
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.i).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.i += 1;
        if b == b'\n' {
            self.line += 1;
            self.col = 1;
        } else if b & 0xC0 != 0x80 {
            // Count characters, not UTF-8 continuation bytes.
            self.col += 1;
        }
        Some(b)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.bump();
        }
    }

    /// Reads a list iteratively, and refuses lists nested deeper than
    /// [`MAX_DEPTH`]: the tree is dropped and walked recursively, so a crafted
    /// file nested a million deep would otherwise overflow the stack.
    fn node(&mut self) -> Result<Sexpr, ParseError> {
        let mut stack: Vec<(Vec<Sexpr>, Pos)> = Vec::new();
        loop {
            self.skip_ws();
            let pos = self.pos();
            match self.peek() {
                None => {
                    let (_, open) = stack.last().expect("inside a list");
                    return Err(ParseError {
                        pos: self.pos(),
                        message: format!(
                            "the list opened at line {}, column {} is not closed",
                            open.line, open.col
                        ),
                    });
                }
                Some(b'(') => {
                    if stack.len() >= MAX_DEPTH {
                        return Err(self.error(&format!(
                            "lists are nested more than {MAX_DEPTH} deep; KiCad files never are"
                        )));
                    }
                    self.bump();
                    stack.push((Vec::new(), pos));
                }
                Some(b')') => {
                    self.bump();
                    let (items, open) = stack.pop().ok_or_else(|| self.error("unexpected `)`"))?;
                    let list = Sexpr::List(items, open);
                    match stack.last_mut() {
                        Some((parent, _)) => parent.push(list),
                        None => return Ok(list),
                    }
                }
                Some(b'"') => {
                    let s = self.string()?;
                    stack
                        .last_mut()
                        .expect("inside a list")
                        .0
                        .push(Sexpr::Str(s, pos));
                }
                Some(_) => {
                    let a = self.atom();
                    stack
                        .last_mut()
                        .expect("inside a list")
                        .0
                        .push(Sexpr::Atom(a, pos));
                }
            }
        }
    }

    fn string(&mut self) -> Result<String, ParseError> {
        let start = self.pos();
        self.bump();
        let mut out = Vec::new();
        loop {
            match self.bump() {
                None => {
                    return Err(ParseError {
                        pos: start,
                        message: "the string is not closed".into(),
                    });
                }
                Some(b'"') => break,
                Some(b'\\') => match self.bump() {
                    Some(b'n') => out.push(b'\n'),
                    Some(b't') => out.push(b'\t'),
                    Some(b'r') => out.push(b'\r'),
                    Some(c) => out.push(c),
                    None => {
                        return Err(ParseError {
                            pos: start,
                            message: "the string is not closed".into(),
                        });
                    }
                },
                Some(c) => out.push(c),
            }
        }
        String::from_utf8(out).map_err(|_| ParseError {
            pos: start,
            message: "the string is not valid UTF-8".into(),
        })
    }

    fn atom(&mut self) -> String {
        let start = self.i;
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'(' | b')' | b'"') {
                break;
            }
            self.bump();
        }
        String::from_utf8_lossy(&self.bytes[start..self.i]).into_owned()
    }
}
