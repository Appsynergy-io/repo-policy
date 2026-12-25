mod comments;
mod kind;
mod lex;
#[cfg(feature = "strip")]
mod printed;
mod python;
#[cfg(feature = "strip")]
mod strip;
mod ts;
mod tsconfig;

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

#[cfg(feature = "strip")]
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
    let found = if root.join(".git").exists() {
        tracked(root)?
    } else {
        walked(root)?
    };
    let config = config(root)?;
    Ok(found
        .into_iter()
        .filter(|rel| root.join(rel).is_file())
        .filter(|rel| !config.exclude.iter().any(|e| covers(e, rel)))
        .collect())
}

fn tracked(root: &Path) -> Result<Vec<String>, String> {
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
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|rel| !rel.is_empty())
        .map(ToOwned::to_owned)
        .collect())
}

fn walked(root: &Path) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    let walk = ignore::WalkBuilder::new(root)
        .hidden(false)
        .parents(false)
        .git_global(false)
        .require_git(false)
        .filter_entry(|entry| {
            entry.depth() == 0
                || !matches!(
                    entry.file_name().to_str(),
                    Some("node_modules" | "target" | ".git")
                )
        })
        .build();
    for entry in walk {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().is_some_and(|kind| kind.is_file()) {
            let rel = entry.path().strip_prefix(root).map_err(|e| e.to_string())?;
            found.push(rel.to_string_lossy().into_owned());
        }
    }
    found.sort();
    Ok(found)
}

fn installed(rel: &str) -> Option<&str> {
    let mut end = 0;
    for part in rel.split('/') {
        end += part.len();
        if part == "node_modules" {
            return rel.get(..end);
        }
        end += 1;
    }
    None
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
    let mut packages = BTreeSet::new();
    for rel in files(root)? {
        if let Some(dir) = installed(&rel) {
            if packages.insert(dir.to_owned()) {
                found.push(Violation {
                    path: dir.to_owned(),
                    line: None,
                    what: "installed packages must not be committed".to_owned(),
                });
            }
            continue;
        }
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

pub fn watched(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths: Vec<PathBuf> = files(root)?.iter().map(|rel| root.join(rel)).collect();
    if root.join(".git").exists() {
        let out = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["rev-parse", "--git-path", "index"])
            .output()
            .map_err(|e| format!("git: {e}"))?;
        paths.push(root.join(String::from_utf8_lossy(&out.stdout).trim()));
    }
    Ok(paths)
}

pub fn enforce(root: &Path) {
    println!("cargo::rerun-if-changed=build.rs");
    match watched(root) {
        Ok(paths) => {
            for path in paths {
                println!("cargo::rerun-if-changed={}", path.display());
            }
        }
        Err(why) => println!("cargo::error=repo-policy: {why}"),
    }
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
