use std::ops::Range;

pub type Span = Range<usize>;

pub struct Scan<'a> {
    src: &'a str,
    b: &'a [u8],
    i: usize,
    out: Vec<Span>,
}

impl<'a> Scan<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            b: src.as_bytes(),
            i: 0,
            out: Vec::new(),
        }
    }

    fn at(&self, ahead: usize) -> u8 {
        self.b.get(self.i + ahead).copied().unwrap_or(0)
    }

    fn before(&self) -> u8 {
        self.i
            .checked_sub(1)
            .and_then(|p| self.b.get(p))
            .copied()
            .unwrap_or(b'\n')
    }

    fn more(&self) -> bool {
        self.i < self.b.len()
    }

    fn starts(&self, what: &str) -> bool {
        self.b[self.i..].starts_with(what.as_bytes())
    }

    fn line_end(&self) -> usize {
        self.find("\n", self.i).unwrap_or(self.b.len())
    }

    fn find(&self, what: &str, from: usize) -> Option<usize> {
        let from = from.min(self.b.len());
        self.b[from..]
            .windows(what.len())
            .position(|w| w == what.as_bytes())
            .map(|at| from + at)
    }

    fn line_comment(&mut self) {
        let end = self.line_end();
        self.out.push(self.i..end);
        self.i = end;
    }

    fn block_comment(&mut self, open: &str, close: &str, nested: bool) {
        let start = self.i;
        self.i += open.len();
        let mut depth = 1;
        while self.more() && depth > 0 {
            if self.starts(close) {
                depth -= 1;
                self.i += close.len();
            } else if nested && self.starts(open) {
                depth += 1;
                self.i += open.len();
            } else {
                self.i += 1;
            }
        }
        self.out.push(start..self.i.min(self.b.len()));
    }

    fn quoted(&mut self, close: &str, escape: Option<u8>) {
        while self.more() {
            if escape == Some(self.b[self.i]) {
                self.i += 2;
            } else if self.starts(close) {
                self.i += close.len();
                return;
            } else {
                self.i += 1;
            }
        }
        self.i = self.b.len();
    }

    fn open(&mut self, quote: &str, escape: Option<u8>) {
        self.i += quote.len();
        self.quoted(quote, escape);
    }
}

fn ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

pub fn rust(src: &str) -> Vec<Span> {
    let mut s = Scan::new(src);
    while s.more() {
        let fresh = !ident(s.before());
        let start = s.i;
        if fresh && raw_string(&mut s) {
            statement(&mut s, start);
            continue;
        }
        match s.at(0) {
            b'"' => {
                s.open("\"", Some(b'\\'));
                statement(&mut s, start);
            }
            b'\'' => char_or_lifetime(&mut s),
            b'/' if s.at(1) == b'/' => s.line_comment(),
            b'/' if s.at(1) == b'*' => s.block_comment("/*", "*/", true),
            _ => s.i += 1,
        }
    }
    s.out
}

const STATEMENTS: [&str; 11] = [
    "ALTER", "ATTACH", "BEGIN", "CREATE", "DELETE", "DROP", "INSERT", "PRAGMA", "SELECT", "UPDATE",
    "WITH",
];

fn statement(s: &mut Scan<'_>, start: usize) {
    let literal = &s.src[start..s.i.min(s.src.len())];
    let Some(quote) = literal.find('"') else {
        return;
    };
    let body = literal[quote + 1..].trim_end_matches(['#', '"']);
    let first = body.split_whitespace().next().unwrap_or("");
    if STATEMENTS.contains(&first) {
        let offset = start + quote + 1;
        let inner = sql(body);
        s.out.extend(
            inner
                .into_iter()
                .map(|span| offset + span.start..offset + span.end),
        );
    }
}

fn raw_string(s: &mut Scan<'_>) -> bool {
    let prefix = if s.starts("br") || s.starts("cr") {
        2
    } else if s.starts("r") {
        1
    } else {
        return false;
    };
    let mut hashes = 0;
    while s.at(prefix + hashes) == b'#' {
        hashes += 1;
    }
    if s.at(prefix + hashes) != b'"' {
        return false;
    }
    s.i += prefix + hashes + 1;
    s.quoted(&format!("\"{}", "#".repeat(hashes)), None);
    true
}

fn char_or_lifetime(s: &mut Scan<'_>) {
    let rest = &s.src[s.i + 1..];
    if rest.starts_with('\\') {
        s.open("'", Some(b'\\'));
        return;
    }
    let width = rest.chars().next().map_or(0, char::len_utf8);
    if width > 0 && s.at(1 + width) == b'\'' {
        s.i += width + 2;
    } else {
        s.i += 1;
    }
}

pub fn swift(src: &str) -> Vec<Span> {
    let mut s = Scan::new(src);
    while s.more() {
        match s.at(0) {
            b'#' if s.at(1) == b'"' => {
                s.i += 2;
                s.quoted("\"#", None);
            }
            b'"' if s.starts("\"\"\"") => s.open("\"\"\"", Some(b'\\')),
            b'"' => s.open("\"", Some(b'\\')),
            b'/' if s.at(1) == b'/' => s.line_comment(),
            b'/' if s.at(1) == b'*' => s.block_comment("/*", "*/", true),
            _ => s.i += 1,
        }
    }
    s.out
}

pub fn css(src: &str) -> Vec<Span> {
    let mut s = Scan::new(src);
    while s.more() {
        match s.at(0) {
            b'"' => s.open("\"", Some(b'\\')),
            b'\'' => s.open("'", Some(b'\\')),
            b'/' if s.at(1) == b'*' => s.block_comment("/*", "*/", false),
            _ => s.i += 1,
        }
    }
    s.out
}

pub fn json(src: &str) -> Vec<Span> {
    let mut s = Scan::new(src);
    while s.more() {
        match s.at(0) {
            b'"' => s.open("\"", Some(b'\\')),
            b'/' if s.at(1) == b'/' => s.line_comment(),
            b'/' if s.at(1) == b'*' => s.block_comment("/*", "*/", false),
            _ => s.i += 1,
        }
    }
    s.out
}

pub fn river(src: &str) -> Vec<Span> {
    let mut s = Scan::new(src);
    while s.more() {
        match s.at(0) {
            b'"' => s.open("\"", Some(b'\\')),
            b'`' => s.open("`", None),
            b'/' if s.at(1) == b'/' => s.line_comment(),
            b'/' if s.at(1) == b'*' => s.block_comment("/*", "*/", false),
            _ => s.i += 1,
        }
    }
    s.out
}

pub fn sql(src: &str) -> Vec<Span> {
    let mut s = Scan::new(src);
    while s.more() {
        match s.at(0) {
            b'\'' => s.open("'", None),
            b'"' => s.open("\"", None),
            b'-' if s.at(1) == b'-' => s.line_comment(),
            b'/' if s.at(1) == b'*' => s.block_comment("/*", "*/", false),
            _ => s.i += 1,
        }
    }
    s.out
}

pub fn toml(src: &str) -> Vec<Span> {
    let mut s = Scan::new(src);
    while s.more() {
        match s.at(0) {
            b'"' if s.starts("\"\"\"") => s.open("\"\"\"", Some(b'\\')),
            b'\'' if s.starts("'''") => s.open("'''", None),
            b'"' => s.open("\"", Some(b'\\')),
            b'\'' => s.open("'", None),
            b'#' => s.line_comment(),
            _ => s.i += 1,
        }
    }
    s.out
}

pub fn powershell(src: &str) -> Vec<Span> {
    let mut s = Scan::new(src);
    while s.more() {
        match s.at(0) {
            b'"' => s.open("\"", Some(b'`')),
            b'\'' => s.open("'", None),
            b'<' if s.at(1) == b'#' => s.block_comment("<#", "#>", false),
            b'#' => s.line_comment(),
            _ => s.i += 1,
        }
    }
    s.out
}

pub fn markup(src: &str) -> Vec<Span> {
    let mut s = Scan::new(src);
    while let Some(at) = s.find("<!--", s.i) {
        s.i = at;
        s.block_comment("<!--", "-->", false);
    }
    s.out
}

pub fn template(src: &str) -> Vec<Span> {
    let mut s = Scan::new(src);
    while let Some(at) = s.find("{{", s.i) {
        s.i = at;
        if s.starts("{{/*") {
            s.block_comment("{{/*", "}}", false);
        } else if s.starts("{{- /*") {
            s.block_comment("{{- /*", "}}", false);
        } else {
            s.i += 2;
        }
    }
    s.out
}

pub fn hash_lines(src: &str, semicolon: bool) -> Vec<Span> {
    let mut s = Scan::new(src);
    while s.more() {
        let end = s.line_end();
        let line = &src[s.i..end];
        let body = line.trim_start();
        let shebang = s.i == 0 && line.starts_with("#!");
        if !shebang && (body.starts_with('#') || semicolon && body.starts_with(';')) {
            s.out.push(s.i + line.len() - body.len()..end);
        }
        s.i = end + 1;
    }
    s.out
}

pub fn hash_words(src: &str) -> Vec<Span> {
    let mut s = Scan::new(src);
    if s.starts("#!") {
        s.i = s.line_end();
    }
    while s.more() {
        match s.at(0) {
            b'"' => s.open("\"", Some(b'\\')),
            b'#' if s.before().is_ascii_whitespace() => s.line_comment(),
            _ => s.i += 1,
        }
    }
    s.out
}

pub fn shell(src: &str) -> Vec<Span> {
    let mut s = Scan::new(src);
    if s.starts("#!") {
        s.i = s.line_end();
    }
    shell_until(&mut s, None);
    s.out
}

fn shell_until(s: &mut Scan<'_>, close: Option<u8>) {
    let mut word_start = true;
    let mut heredocs: Vec<(String, bool)> = Vec::new();
    let mut depth = 0usize;
    while s.more() {
        let ch = s.at(0);
        if ch == b'\n' {
            s.i += 1;
            for (delimiter, tabs) in heredocs.drain(..) {
                skip_heredoc(s, &delimiter, tabs);
            }
            word_start = true;
            continue;
        }
        if ch == b'#' && word_start {
            s.line_comment();
            continue;
        }
        if close == Some(ch) && depth == 0 {
            s.i += 1;
            return;
        }
        word_start = false;
        match ch {
            b'\\' => s.i += 2,
            b'\'' => s.open("'", None),
            b'"' => shell_double(s),
            b'`' => s.i += 1,
            b'$' if s.at(1) == b'\'' => {
                s.i += 2;
                s.quoted("'", Some(b'\\'));
            }
            b'$' if s.at(1) == b'{' => shell_param(s),
            b'$' if s.starts("$((") => shell_arith(s),
            b'$' if s.at(1) == b'(' => {
                s.i += 2;
                shell_until(s, Some(b')'));
            }
            b'<' if s.starts("<<<") => s.i += 3,
            b'<' if s.starts("<<") => {
                if let Some(doc) = heredoc_start(s) {
                    heredocs.push(doc);
                }
            }
            b'(' => {
                depth += 1;
                s.i += 1;
                word_start = true;
            }
            b')' => {
                depth = depth.saturating_sub(1);
                s.i += 1;
                word_start = true;
            }
            _ => {
                word_start = matches!(ch, b' ' | b'\t' | b';' | b'&' | b'|');
                s.i += 1;
            }
        }
    }
}

fn shell_double(s: &mut Scan<'_>) {
    s.i += 1;
    while s.more() {
        match s.at(0) {
            b'\\' => s.i += 2,
            b'"' => {
                s.i += 1;
                return;
            }
            b'$' if s.starts("$((") => shell_arith(s),
            b'$' if s.at(1) == b'(' => {
                s.i += 2;
                shell_until(s, Some(b')'));
            }
            b'$' if s.at(1) == b'{' => shell_param(s),
            _ => s.i += 1,
        }
    }
}

fn shell_param(s: &mut Scan<'_>) {
    s.i += 2;
    let mut depth = 1;
    while s.more() && depth > 0 {
        match s.at(0) {
            b'\\' => s.i += 2,
            b'"' => shell_double(s),
            b'\'' => s.open("'", None),
            b'{' => {
                depth += 1;
                s.i += 1;
            }
            b'}' => {
                depth -= 1;
                s.i += 1;
            }
            _ => s.i += 1,
        }
    }
}

fn shell_arith(s: &mut Scan<'_>) {
    s.i += 3;
    let mut depth = 2;
    while s.more() && depth > 0 {
        match s.at(0) {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        s.i += 1;
    }
}

fn heredoc_start(s: &mut Scan<'_>) -> Option<(String, bool)> {
    s.i += 2;
    let tabs = s.at(0) == b'-';
    if tabs {
        s.i += 1;
    }
    while matches!(s.at(0), b' ' | b'\t') {
        s.i += 1;
    }
    let start = s.i;
    while s.more() && !b" \t\n;&|()<>".contains(&s.at(0)) {
        s.i += 1;
    }
    let word: String = s.src[start..s.i]
        .chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\'))
        .collect();
    (!word.is_empty()).then_some((word, tabs))
}

fn skip_heredoc(s: &mut Scan<'_>, delimiter: &str, tabs: bool) {
    while s.more() {
        let end = s.line_end();
        let line = s.src[s.i..end].trim_end_matches('\r');
        s.i = (end + 1).min(s.b.len());
        let line = if tabs {
            line.trim_start_matches('\t')
        } else {
            line
        };
        if line == delimiter {
            return;
        }
    }
}

pub struct Block {
    pub key: String,
    pub body: Span,
    pub indent: usize,
}

pub fn yaml(src: &str) -> (Vec<Span>, Vec<Block>) {
    let mut s = Scan::new(src);
    let mut blocks = Vec::new();
    while s.more() {
        let start = s.i;
        yaml_line(&mut s);
        let line = &src[start..s.i.min(src.len())];
        let comment = s.out.last().filter(|c| c.start >= start).map(|c| c.start);
        let code = &src[start..comment.unwrap_or(start + line.len())];
        s.i = (s.i + 1).min(src.len());
        if let Some(key) = block_key(code) {
            let parent = code.len() - code.trim_start_matches(' ').len();
            if let Some(block) = block_body(&mut s, key, parent) {
                blocks.push(block);
            }
        }
    }
    (s.out, blocks)
}

fn yaml_line(s: &mut Scan<'_>) {
    while s.more() && s.at(0) != b'\n' {
        let opens = matches!(s.before(), b' ' | b'\t' | b'\n' | b'[' | b'{' | b',');
        match s.at(0) {
            b'"' if opens => s.open("\"", Some(b'\\')),
            b'\'' if opens => s.open("'", None),
            b'#' if s.before().is_ascii_whitespace() => s.line_comment(),
            _ => s.i += 1,
        }
    }
}

fn block_key(code: &str) -> Option<String> {
    let code = code.trim();
    let header = code.rfind(['|', '>'])?;
    let (head, tail) = code.split_at(header);
    if !tail[1..]
        .chars()
        .all(|c| c.is_ascii_digit() || "+-".contains(c))
    {
        return None;
    }
    let head = head.trim_end();
    if head == "-" || head.ends_with(" -") {
        return Some(String::new());
    }
    let key = head.strip_suffix(':')?;
    let key = key.trim_start_matches("- ").trim();
    Some(key.trim_matches(['"', '\'']).to_owned())
}

fn block_body(s: &mut Scan<'_>, key: String, parent: usize) -> Option<Block> {
    let start = s.i;
    let mut indent = None;
    while s.more() {
        let end = s.line_end();
        let line = &s.src[s.i..end];
        if !line.trim().is_empty() {
            let width = line.len() - line.trim_start_matches(' ').len();
            if width <= parent && !(parent == 0 && width > 0) {
                break;
            }
            indent.get_or_insert(width);
        }
        s.i = (end + 1).min(s.b.len());
        if end == s.b.len() {
            break;
        }
    }
    Some(Block {
        key,
        body: start..s.i,
        indent: indent?,
    })
}
