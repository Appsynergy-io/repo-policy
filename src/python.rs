use crate::kind::{Kind, of};
use crate::lex;

const NAME: &str = concat!("pyth", "on");

pub fn is_source(rel: &str, src: &str) -> bool {
    let extension = rel.rsplit_once('.').map_or("", |(_, e)| e);
    matches!(extension, "py" | "pyi" | "pyw" | "pyc" | "pyo" | "ipynb")
        || src
            .lines()
            .next()
            .is_some_and(|l| l.starts_with("#!") && l.contains(NAME))
}

pub fn calls(rel: &str, src: &str) -> Vec<usize> {
    let Some(kind) = of(rel, src) else {
        return Vec::new();
    };
    let quoted_only = match kind {
        Kind::Rust | Kind::Script | Kind::Toml => true,
        Kind::Shell | Kind::Yaml | Kind::Toml | Kind::Powershell | Kind::HashLines | Kind::Unit => {
            false
        }
        _ => return Vec::new(),
    };
    let comments = if kind == Kind::Rust {
        lex::rust(src)
    } else {
        Vec::new()
    };
    let mut lines = Vec::new();
    let lower = src.to_ascii_lowercase();
    for (at, _) in lower.match_indices(NAME) {
        if comments.iter().any(|c| c.contains(&at)) {
            continue;
        }
        let before = lower[..at].chars().next_back().unwrap_or('\n');
        let rest =
            lower[at + NAME.len()..].trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        let after = rest.chars().next().unwrap_or('\n');
        let hit = if quoted_only {
            let line = lower[..at].rsplit('\n').next().unwrap_or("");
            let launched = [
                "new(",
                "spawn(",
                "spawnsync(",
                "exec(",
                "execfile(",
                "execfilesync(",
            ]
            .iter()
            .any(|call| {
                line.rsplit_once(call)
                    .is_some_and(|(_, between)| !between.contains([',', ')']))
            }) && matches!(before, '"' | '\'' | '`' | '/')
                && matches!(after, '"' | '\'' | '`' | ' ');
            launched || rest.starts_with(" -c ") || rest.starts_with(" -m ")
        } else {
            !(before.is_alphanumeric() || matches!(before, '_' | '-' | '.'))
                && !(after.is_alphanumeric() || matches!(after, '_' | '-'))
        };
        if hit {
            lines.push(src[..at].matches('\n').count() + 1);
        }
    }
    lines.dedup();
    lines
}
