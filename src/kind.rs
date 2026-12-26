use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Rust,
    Script,
    Swift,
    Css,
    Json,
    River,
    Sql,
    Toml,
    Powershell,
    Markup,
    Template,
    Shell,
    Yaml,
    HashWords,
    HashLines,
    Unit,
}

pub fn of(rel: &str, src: &str) -> Option<Kind> {
    let path = Path::new(rel);
    let name = path.file_name()?.to_str()?;
    if name.contains("Dockerfile") || name == "Caddyfile" {
        return Some(Kind::HashLines);
    }
    if name == "PKGBUILD" {
        return Some(Kind::Shell);
    }
    if name.starts_with(".env") || matches!(name, "Justfile" | "justfile" | "Makefile" | "makefile")
    {
        return Some(Kind::HashLines);
    }
    if name.starts_with('.') && name.ends_with("ignore") || name == ".gitattributes" {
        return Some(Kind::HashLines);
    }
    let by_shebang = || {
        let first = src.lines().next()?;
        (first.starts_with("#!") && first.ends_with("sh")).then_some(Kind::Shell)
    };
    let Some(extension) = path.extension().and_then(|e| e.to_str()) else {
        return by_shebang();
    };
    Some(match extension {
        "rs" => Kind::Rust,
        "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => Kind::Script,
        "swift" => Kind::Swift,
        "css" => Kind::Css,
        "json" | "jsonc" => Kind::Json,
        "river" => Kind::River,
        "sql" => Kind::Sql,
        "toml" => Kind::Toml,
        "ps1" => Kind::Powershell,
        "html" | "svg" | "xml" | "wxs" => Kind::Markup,
        "tmpl" => Kind::Template,
        "sh" | "bash" | "install" => Kind::Shell,
        "yaml" | "yml" => Kind::Yaml,
        "nft" | "hcl" => Kind::HashWords,
        "conf" | "env" => Kind::HashLines,
        "service" | "timer" | "socket" | "slice" | "network" | "netdev" => Kind::Unit,
        _ => return by_shebang(),
    })
}
