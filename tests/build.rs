#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::process::Command;

const BUILD: &str = "fn main() {\n    repo_policy::enforce(std::path::Path::new(env!(\"CARGO_MANIFEST_DIR\")));\n}\n";

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let policy = env!("CARGO_MANIFEST_DIR");
    let manifest = format!(
        "[package]\nname = \"guarded\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[workspace]\n\n[build-dependencies]\nrepo-policy = {{ path = {policy:?}, default-features = false }}\n"
    );
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("Cargo.toml"), manifest).unwrap();
    fs::write(root.join("build.rs"), BUILD).unwrap();
    fs::write(root.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
    fs::write(root.join(".gitignore"), "/target\n").unwrap();
    fs::copy(
        Path::new(policy).join("Cargo.lock"),
        root.join("Cargo.lock"),
    )
    .unwrap();
    let made = Command::new("git").args(["init", "-q"]).arg(root).status();
    assert!(made.unwrap().success());
    dir
}

fn cargo_check(root: &Path) -> (bool, String) {
    let out = Command::new(env!("CARGO"))
        .args(["check", "--offline"])
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn cargo_check_refuses_a_violation_and_passes_once_it_is_gone() {
    let dir = project();
    let root = dir.path();
    let (passed, said) = cargo_check(root);
    assert!(passed, "{said}");

    let banned_language = format!("tool.{}", concat!("p", "y"));
    let violations = [
        ("src/extra.rs", "pub fn b() {}\n// why\n", "src/extra.rs:2"),
        ("src/doc.rs", "/// why\npub fn b() {}\n", "src/doc.rs:1"),
        (
            banned_language.as_str(),
            "x = 1\n",
            banned_language.as_str(),
        ),
        (
            "tsconfig.json",
            "{ \"compilerOptions\": { \"strict\": false } }\n",
            "tsconfig.json",
        ),
    ];
    for (path, text, named) in violations {
        fs::write(root.join(path), text).unwrap();
        let (passed, said) = cargo_check(root);
        assert!(!passed, "{path} was accepted");
        assert!(said.contains(named), "{path} is not named in: {said}");
        fs::remove_file(root.join(path)).unwrap();
        let (passed, said) = cargo_check(root);
        assert!(passed, "still refused without {path}: {said}");
    }
}
