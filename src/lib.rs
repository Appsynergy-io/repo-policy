mod comments;
mod kind;
mod lex;
mod python;
mod strip;
mod ts;
mod tsconfig;

use std::fmt;
use std::fs;
use std::path::Path;
use std::process::Command;

use serde::Deserialize;

pub use strip::{Outcome, strip};

const CONFIG: &str = "repo-policy.toml";

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    forbid_extensions: Vec<String>,
    #[serde(default)]
    allow_python: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Violation {
    pub path: String,
    pub line: Option<usize>,
    pub what: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{}:{line}: {}", self.path, self.what),
            None => write!(f, "{}: {}", self.path, self.what),
        }
    }
}

pub fn files(root: &Path) -> Result<Vec<String>, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    let config = config(root)?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|rel| !rel.is_empty() && root.join(rel).is_file())
        .filter(|rel| !config.exclude.iter().any(|e| covers(e, rel)))
        .map(ToOwned::to_owned)
        .collect())
}

fn covers(pattern: &str, rel: &str) -> bool {
    pattern.strip_suffix('/').map_or(pattern == rel, |dir| {
        rel.strip_prefix(dir).is_some_and(|r| r.starts_with('/'))
    })
}

fn config(root: &Path) -> Result<Config, String> {
    let path = root.join(CONFIG);
    if !path.exists() {
        return Ok(Config::default());
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("{CONFIG}: {e}"))?;
    toml::from_str(&text).map_err(|e| format!("{CONFIG}: {e}"))
}

pub fn check(root: &Path) -> Result<Vec<Violation>, String> {
    let config = config(root)?;
    let mut found = Vec::new();
    for rel in files(root)? {
        let mut add = |line, what: &str| {
            found.push(Violation {
                path: rel.clone(),
                line,
                what: what.to_owned(),
            });
        };
        let extension = rel.rsplit_once('.').map_or("", |(_, e)| e);
        if config.forbid_extensions.iter().any(|e| e == extension) {
            add(None, "this file type is forbidden here; write it in Rust");
        }
        let Ok(src) = fs::read_to_string(root.join(&rel)) else {
            if python::is_source(&rel, "") {
                add(None, "Python is forbidden");
            }
            continue;
        };
        if python::is_source(&rel, &src) {
            add(None, "Python is forbidden");
            continue;
        }
        let calls = if config.allow_python.iter().any(|p| covers(p, &rel)) {
            Vec::new()
        } else {
            python::calls(&rel, &src)
        };
        for line in calls {
            add(Some(line), "Python is forbidden");
        }
        match comments::find(&rel, &src) {
            Ok(spans) => {
                for span in spans {
                    let line = src[..span.start].matches('\n').count() + 1;
                    add(Some(line), "comments are forbidden");
                }
            }
            Err(why) => add(None, &format!("cannot be parsed: {why}")),
        }
        if tsconfig::is_config(&rel) {
            for problem in tsconfig::problems(&root.join(&rel)) {
                add(None, &problem);
            }
        }
    }
    Ok(found)
}

pub fn enforce(root: &Path) {
    println!("cargo::rerun-if-changed=NONEXISTENT_ALWAYS_RUN");
    match check(root) {
        Ok(found) => {
            for violation in found.iter().take(50) {
                println!("cargo::error={violation}");
            }
            if found.len() > 50 {
                println!("cargo::error=and {} more", found.len() - 50);
            }
        }
        Err(why) => println!("cargo::error=repo-policy: {why}"),
    }
}
