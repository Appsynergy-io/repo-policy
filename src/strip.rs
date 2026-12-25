use std::path::Path;

use proc_macro2::{TokenStream, TokenTree};

use crate::comments;
use crate::kind::{Kind, of};
use crate::lex::{self, Span};
use crate::printed::printed;

pub enum Outcome {
    Clean,
    Stripped(String),
    Refused(String),
}

const DOC_CONSUMERS: [&str; 9] = [
    "Parser",
    "Args",
    "Subcommand",
    "ValueEnum",
    "ToSchema",
    "IntoParams",
    "JsonSchema",
    "OpenApi",
    "utoipa::path",
];

pub fn strip(rel: &str, src: &str) -> Outcome {
    if rel.ends_with(".sql") && rel.split('/').any(|part| part == "migrations") {
        return match comments::find(rel, src) {
            Ok(spans) if spans.is_empty() => Outcome::Clean,
            _ => Outcome::Refused("applied migrations may be checksummed; exclude them".into()),
        };
    }
    let spans = match comments::find(rel, src) {
        Ok(spans) if spans.is_empty() => return Outcome::Clean,
        Ok(spans) => spans,
        Err(why) => return Outcome::Refused(why),
    };
    let kind = of(rel, src);
    if kind == Some(Kind::Rust)
        && let Some(why) = meaningful_docs(src, &spans)
    {
        return Outcome::Refused(why);
    }
    if kind == Some(Kind::Script)
        && let Some(span) = spans.iter().find(|s| src[(*s).clone()].contains("@ts-"))
    {
        let line = src[..span.start].matches('\n').count() + 1;
        return Outcome::Refused(format!("line {line} suppresses the type checker"));
    }
    if let Some(span) = spans.iter().find(|s| placeholder(&src[(*s).clone()])) {
        let line = src[..span.start].matches('\n').count() + 1;
        return Outcome::Refused(format!(
            "line {line} looks like a placeholder a build fills in"
        ));
    }
    let out = remove(src, &spans);
    match unchanged(rel, kind, src, &out) {
        Ok(()) => Outcome::Stripped(out),
        Err(why) => Outcome::Refused(why),
    }
}

fn placeholder(comment: &str) -> bool {
    comment
        .strip_prefix("<!--")
        .and_then(|c| c.strip_suffix("-->"))
        .map(str::trim)
        .is_some_and(|name| !name.is_empty() && !name.contains(char::is_whitespace))
}

fn meaningful_docs(src: &str, spans: &[Span]) -> Option<String> {
    let docs: Vec<&str> = spans
        .iter()
        .map(|s| &src[s.clone()])
        .filter(|c| {
            ["///", "//!", "/**", "/*!"]
                .iter()
                .any(|d| c.starts_with(d))
        })
        .collect();
    if docs.is_empty() {
        return None;
    }
    if docs.iter().any(|d| d.contains("```")) {
        return Some("a doc comment holds a doctest; move it to a test first".into());
    }
    let mut code = src.to_owned();
    for span in spans.iter().rev() {
        code.replace_range(span.clone(), " ");
    }
    let derives = code
        .split("derive(")
        .skip(1)
        .filter_map(|rest| rest.split(')').next())
        .flat_map(|list| list.split(','))
        .filter_map(|item| item.trim().rsplit("::").next())
        .any(|item| DOC_CONSUMERS.contains(&item));
    (derives || code.contains("utoipa::path") || code.contains("#[tool"))
        .then(|| "doc comments here become help or schema text; make them attributes first".into())
}

fn remove(src: &str, spans: &[Span]) -> String {
    let mut out = String::with_capacity(src.len());
    let mut at = 0;
    for span in spans {
        if span.start < at {
            continue;
        }
        out.push_str(&src[at..span.start]);
        at = span.end;
        let line_start = out.rfind('\n').map_or(0, |n| n + 1);
        let alone_before = out[line_start..].trim().is_empty();
        let rest = &src[at..];
        let line_rest = rest.split('\n').next().unwrap_or("");
        let alone_after = line_rest.trim().is_empty();
        if alone_before && alone_after {
            out.truncate(line_start);
            at = (at + line_rest.len() + 1).min(src.len());
            let blank_above = out.is_empty() || out.ends_with("\n\n");
            let next = src[at..].split('\n').next().unwrap_or("");
            if blank_above && next.trim().is_empty() && at < src.len() {
                at = (at + next.len() + 1).min(src.len());
            }
        } else if alone_after {
            out.truncate(out.trim_end_matches([' ', '\t']).len());
            at += line_rest.len();
        } else if !out.ends_with(char::is_whitespace) && !rest.starts_with(char::is_whitespace) {
            out.push(' ');
        }
    }
    out.push_str(&src[at..]);
    out
}

fn unchanged(rel: &str, kind: Option<Kind>, before: &str, after: &str) -> Result<(), String> {
    let same = match kind {
        Some(Kind::Rust) => tokens(before)? == tokens(after)?,
        Some(Kind::Script) => {
            let path = Path::new(rel);
            canonical(&printed(path, before)?) == canonical(&printed(path, after)?)
        }
        Some(Kind::Toml) => {
            let parse = |text: &str| toml::from_str::<toml::Table>(text).map_err(|e| e.to_string());
            parse(before)? == parse(after)?
        }
        Some(Kind::Json) => {
            let parse = |text: &str| {
                jsonc_parser::parse_to_serde_value(text, &jsonc_parser::ParseOptions::default())
                    .map_err(|e| e.to_string())
            };
            parse(before)? == parse(after)?
        }
        _ => residue(rel, before)? == residue(rel, after)?,
    };
    if !same {
        return Err("stripping would change the code".into());
    }
    if comments::find(rel, after)?.is_empty() {
        Ok(())
    } else {
        Err("comments remain after stripping".into())
    }
}

fn canonical(printed: &str) -> String {
    let joined: String = printed.lines().map(str::trim).collect();
    joined.replace("{}", "")
}

fn residue(rel: &str, src: &str) -> Result<Vec<String>, String> {
    let mut code = src.to_owned();
    for span in comments::find(rel, src)?.iter().rev() {
        code.replace_range(span.clone(), "");
    }
    Ok(code
        .lines()
        .map(|l| l.trim_end().to_owned())
        .filter(|l| !l.is_empty())
        .collect())
}

fn tokens(src: &str) -> Result<Vec<String>, String> {
    let mut code = src.to_owned();
    for span in lex::rust(src).iter().rev() {
        code.replace_range(span.clone(), " ");
    }
    let stream: TokenStream = code.parse().map_err(|e| format!("{e}"))?;
    let mut out = Vec::new();
    flatten(stream, &mut out);
    Ok(out)
}

fn flatten(stream: TokenStream, out: &mut Vec<String>) {
    for tree in stream {
        if let TokenTree::Group(group) = tree {
            out.push(format!("{:?}", group.delimiter()));
            flatten(group.stream(), out);
            out.push("end".into());
        } else {
            out.push(tree.to_string());
        }
    }
}
