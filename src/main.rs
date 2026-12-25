use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use repo_policy::{Outcome, check, files, strip};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let root = PathBuf::from(args.next().unwrap_or_else(|| ".".into()));
    let result = match command.as_str() {
        "check" => run_check(&root, false),
        "summary" => run_check(&root, true),
        "strip" => run_strip(&root),
        _ => {
            eprintln!("usage: repo-policy <check|summary|strip> [DIR]");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("repo-policy: {why}");
            ExitCode::from(2)
        }
    }
}

fn run_check(root: &std::path::Path, summary: bool) -> Result<bool, String> {
    let found = check(root)?;
    if summary {
        let mut counts: BTreeMap<(String, String), usize> = BTreeMap::new();
        for violation in &found {
            let extension = violation.path.rsplit('.').next().unwrap_or("").to_owned();
            let what = violation.what.chars().take(60).collect();
            *counts.entry((what, extension)).or_default() += 1;
        }
        for ((what, extension), count) in counts {
            println!("{count:6} {extension:12} {what}");
        }
    } else {
        for violation in &found {
            println!("{violation}");
        }
    }
    println!("repo-policy: {} violation(s)", found.len());
    Ok(found.is_empty())
}

fn run_strip(root: &std::path::Path) -> Result<bool, String> {
    let mut stripped = 0;
    let mut refused = 0;
    for rel in files(root)? {
        let path = root.join(&rel);
        let Ok(src) = fs::read_to_string(&path) else {
            continue;
        };
        match strip(&rel, &src) {
            Outcome::Clean => {}
            Outcome::Stripped(out) => {
                fs::write(&path, out).map_err(|e| format!("{rel}: {e}"))?;
                stripped += 1;
            }
            Outcome::Refused(why) => {
                println!("{rel}: {why}");
                refused += 1;
            }
        }
    }
    println!("repo-policy: stripped {stripped}, refused {refused}");
    Ok(refused == 0)
}
