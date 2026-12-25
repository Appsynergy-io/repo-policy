use std::path::Path;

use crate::kind::{Kind, of};
use crate::lex::{self, Span};
use crate::ts;

pub fn find(rel: &str, src: &str) -> Result<Vec<Span>, String> {
    let Some(kind) = of(rel, src) else {
        return Ok(Vec::new());
    };
    let spans = match kind {
        Kind::Rust => lex::rust(src),
        Kind::Script => ts::parse(Path::new(rel), src)?.comments,
        Kind::Swift => lex::swift(src),
        Kind::Css => lex::css(src),
        Kind::Json => lex::json(src),
        Kind::River => lex::river(src),
        Kind::Sql => lex::sql(src),
        Kind::Toml => lex::toml(src),
        Kind::Powershell => lex::powershell(src),
        Kind::Markup => lex::markup(src),
        Kind::Template => lex::template(src),
        Kind::Shell => lex::shell(src),
        Kind::HashWords => lex::hash_words(src),
        Kind::HashLines => lex::hash_lines(src, false),
        Kind::Unit => lex::hash_lines(src, true),
        Kind::Yaml => return yaml(rel, src),
    };
    Ok(spans
        .into_iter()
        .filter(|span| !directive(kind, &src[span.clone()]))
        .collect())
}

fn yaml(rel: &str, src: &str) -> Result<Vec<Span>, String> {
    let (spans, blocks) = lex::yaml(src);
    let mut all: Vec<Span> = spans
        .into_iter()
        .filter(|span| !directive(Kind::Yaml, &src[span.clone()]))
        .collect();
    for block in blocks {
        let name = match block.key.as_str() {
            "run" if rel.starts_with(".github/") => "run.sh",
            "filters" if rel.starts_with(".github/") => "filters.yaml",
            key => key,
        };
        let body = &src[block.body.clone()];
        let (text, map) = dedent(body, block.indent);
        for span in find(name, &text)? {
            let start = position(&map, span.start);
            all.push(block.body.start + start..block.body.start + start + span.len());
        }
    }
    all.sort_by_key(|span| span.start);
    Ok(all)
}

fn dedent(body: &str, indent: usize) -> (String, Vec<(usize, usize)>) {
    let mut text = String::new();
    let mut map = Vec::new();
    let mut at = 0;
    for line in body.split_inclusive('\n') {
        let cut = if line.trim().is_empty() {
            line.trim_end_matches('\n').len().min(indent)
        } else {
            indent.min(line.len())
        };
        map.push((text.len(), at + cut));
        text.push_str(&line[cut..]);
        at += line.len();
    }
    (text, map)
}

fn position(map: &[(usize, usize)], at: usize) -> usize {
    map.iter()
        .rev()
        .find(|(from, _)| *from <= at)
        .map_or(at, |(from, to)| to + at - from)
}

fn directive(kind: Kind, comment: &str) -> bool {
    match kind {
        Kind::Shell => comment
            .strip_prefix('#')
            .map(str::trim)
            .and_then(|c| c.strip_prefix("shellcheck disable="))
            .is_some_and(|codes| {
                !codes.is_empty()
                    && codes
                        .bytes()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b',')
            }),
        Kind::Yaml => comment
            .strip_prefix('#')
            .map(str::trim)
            .and_then(|c| c.strip_prefix("zizmor: ignore["))
            .and_then(|c| c.strip_suffix(']'))
            .is_some_and(|rules| !rules.is_empty() && !rules.contains(['[', ']', '#'])),
        Kind::HashLines => ["# syntax=", "# check=", "# escape="]
            .iter()
            .any(|known| comment.starts_with(known) && !comment[known.len()..].contains(' ')),
        Kind::Script => script_directive(comment),
        _ => false,
    }
}

fn script_directive(comment: &str) -> bool {
    if comment.starts_with("/// <reference ") && comment.trim_end().ends_with("/>") {
        return true;
    }
    let body = comment
        .strip_prefix("//")
        .or_else(|| {
            comment
                .strip_prefix("/*")
                .and_then(|c| c.strip_suffix("*/"))
        })
        .map_or("", str::trim);
    if matches!(
        body,
        "#__PURE__"
            | "@__PURE__"
            | "@vite-ignore"
            | "#__NO_SIDE_EFFECTS__"
            | "@__NO_SIDE_EFFECTS__"
    ) {
        return true;
    }
    ["eslint-disable-next-line ", "eslint-disable-line "]
        .iter()
        .find_map(|known| body.strip_prefix(known))
        .is_some_and(|rules| {
            !rules.contains("--")
                && rules
                    .split(',')
                    .all(|rule| !rule.trim().is_empty() && !rule.trim().contains(' '))
        })
}
