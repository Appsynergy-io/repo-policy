#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::process::Command;

use repo_policy::{Outcome, check, strip, watched};

const SNAKE: &str = concat!("pyth", "on3");

fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let done = Command::new("git")
        .args(["init", "-q"])
        .arg(dir.path())
        .status()
        .unwrap();
    assert!(done.success());
    for (rel, text) in files {
        let path = dir.path().join(rel);
        fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

fn lines(rel: &str, text: &str) -> Vec<usize> {
    check(repo(&[(rel, text)]).path())
        .unwrap()
        .into_iter()
        .filter_map(|v| v.line)
        .collect()
}

fn stripped(rel: &str, text: &str) -> String {
    match strip(rel, text) {
        Outcome::Stripped(out) => out,
        Outcome::Clean => panic!("nothing found in {rel}"),
        Outcome::Refused(why) => panic!("{rel}: {why}"),
    }
}

fn refused(rel: &str, text: &str) -> String {
    match strip(rel, text) {
        Outcome::Refused(why) => why,
        _ => panic!("{rel} was not refused"),
    }
}

#[test]
fn planted_comment_fails_in_every_language() {
    let planted = [
        ("a.rs", "fn a() {}\n// x\n"),
        ("doc.rs", "fn a() {}\n/// x\nfn b() {}\n"),
        ("a.ts", "export const a = 1;\n// x\n"),
        ("a.tsx", "export const a = (\n  <p>{/* x */}</p>\n);\n"),
        ("a.mjs", "export const a = 1;\n/* x */\n"),
        ("a.swift", "let a = 1\n// x\n"),
        ("a.css", "a { color: red }\n/* x */\n"),
        ("a.jsonc", "{\n// x\n\"a\": 1 }\n"),
        ("a.sql", concat!("SELECT 1;\n-", "- x\n")),
        ("a.toml", "a = 1\n# x\n"),
        ("a.yaml", "a: 1\n# x\n"),
        ("a.sh", "#!/bin/sh\n# x\n"),
        ("a.nft", "table inet a {}\n# x\n"),
        ("a.conf", "a = 1\n# x\n"),
        ("a.service", "[Unit]\n; x\n"),
        ("a.ps1", "$a = 1\n# x\n"),
        ("a.html", "<p>\n<!-- x -->\n</p>\n"),
        ("Dockerfile", "FROM scratch\n# x\n"),
        (".gitignore", "target\n# x\n"),
        (".env.example", "A=1\n# x\n"),
        ("PKGBUILD", "pkgname=a\n# x\n"),
        ("a.install", "post_install() { :; }\n# x\n"),
        ("Justfile", "a:\n# x\n"),
        ("Makefile", "a:\n# x\n"),
    ];
    for (rel, text) in planted {
        assert_eq!(lines(rel, text), [2], "{rel}");
    }
}

#[test]
fn text_that_only_looks_like_a_comment_passes() {
    let fine = [
        (
            "a.rs",
            "fn a<'a>(x: &'a str) -> &'a str {\n    let _ = (\"// no\", r#\"/* no \"// */\"#, b\"//\", '/', '\"', '\\'', b'\"', 'é');\n    x\n}\n",
        ),
        (
            "a.ts",
            "export const a = \"// no\";\nexport const b = `/* ${a} // no */`;\nexport const c = /\\/\\*/u;\nexport const d = 4 / 2 / 1;\n",
        ),
        ("a.tsx", "export const a = <p>https://x.test // text</p>;\n"),
        ("a.css", "a { background: url(\"//x.test/*.png\") }\n"),
        ("a.sql", "SELECT 'it''s -- no', '/* no */';\n"),
        ("a.toml", "a = \"# no\"\nb = '''\n# no\n'''\n"),
        (
            "a.yaml",
            "a: x#no\nb: \"# no\"\nc: don't\nd: |\n  # raw text\n",
        ),
        (
            "a.sh",
            "#!/bin/sh\necho ${#a} \"$(printf '# no')\" a#b $((16#ff))\ncat <<'EOF'\n# no\nEOF\n",
        ),
        ("a.swift", "let a = \"// no\"\n"),
        ("a.html", "<a href=\"//x.test\">x</a>\n"),
    ];
    for (rel, text) in fine {
        assert_eq!(check(repo(&[(rel, text)]).path()).unwrap(), [], "{rel}");
    }
}

#[test]
fn only_bare_machine_directives_are_allowed() {
    let fine = [
        ("a.sh", "#!/bin/sh\n# shellcheck disable=SC2086\necho $a\n"),
        (
            ".github/workflows/a.yml",
            "a: b@c # zizmor: ignore[unpinned-uses]\n",
        ),
        (
            "a.ts",
            "export const a = /* @__PURE__ */ Object.freeze({});\n",
        ),
        ("Dockerfile", "# syntax=docker/dockerfile:1\nFROM scratch\n"),
    ];
    for (rel, text) in fine {
        assert_eq!(check(repo(&[(rel, text)]).path()).unwrap(), [], "{rel}");
    }
    let prose = [
        ("a.sh", "#!/bin/sh\n# shellcheck disable=SC2086 because\n"),
        ("a.ts", "\n// eslint-disable-next-line no-console\n"),
        ("a.ts", "\n// @ts-ignore\n"),
        ("a.rs", "\n// SAFETY: fine\n"),
    ];
    for (rel, text) in prose {
        assert_eq!(lines(rel, text), [2], "{text}");
    }
}

#[test]
fn comments_inside_embedded_config_are_found() {
    let workflow = "jobs:\n  a:\n    steps:\n      - run: |\n          echo hi\n          # x\n";
    assert_eq!(lines(".github/workflows/a.yml", workflow), [6]);
    let map = "data:\n  unbound.conf: |\n    server:\n      # x\n      port: 53\n  b: 1\n";
    assert_eq!(lines("a.yaml", map), [4]);
    assert_eq!(
        stripped("a.yaml", map),
        "data:\n  unbound.conf: |\n    server:\n      port: 53\n  b: 1\n"
    );
}

#[test]
fn interpreter_files_and_calls_are_found() {
    let dir = repo(&[
        ("a.py", "x = 1\n"),
        ("tool", &format!("#!/usr/bin/env {SNAKE}\nx = 1\n")),
        ("run.sh", &format!("#!/bin/sh\n{SNAKE} -c 1\n")),
        ("job.yaml", &format!("image: docker.io/library/{SNAKE}:3\n")),
        ("Dockerfile", &format!("RUN apt-get install {SNAKE}\n")),
        (
            "t.rs",
            &format!("fn a() {{ Command::new(\"{SNAKE}\"); }}\n"),
        ),
        ("ok.sh", "#!/bin/sh\necho monty\n"),
    ]);
    let mut paths: Vec<String> = check(dir.path())
        .unwrap()
        .into_iter()
        .filter(|v| v.what.contains("forbidden"))
        .map(|v| v.path)
        .collect();
    paths.sort();
    assert_eq!(
        paths,
        ["Dockerfile", "a.py", "job.yaml", "run.sh", "t.rs", "tool"]
    );
}

#[test]
fn loose_type_checking_is_found_through_extends() {
    let strict = "{\"compilerOptions\":{\"strict\":true,\"noUncheckedIndexedAccess\":true,\"exactOptionalPropertyTypes\":true,\"noImplicitReturns\":true,\"noImplicitOverride\":true,\"noFallthroughCasesInSwitch\":true}}";
    let dir = repo(&[
        ("tsconfig.base.json", strict),
        ("good/tsconfig.json", "{\"extends\":\"../tsconfig.base\"}"),
        (
            "js/tsconfig.json",
            "{\"extends\":\"../tsconfig.base.json\",\"compilerOptions\":{\"allowJs\":true}}",
        ),
        (
            "off/tsconfig.json",
            "{\"extends\":\"../tsconfig.base.json\",\"compilerOptions\":{\"strictNullChecks\":false,\"noImplicitReturns\":false}}",
        ),
        (
            "bare/tsconfig.json",
            "{\"compilerOptions\":{\"strict\":true}}",
        ),
        ("root/tsconfig.json", "{\"files\":[],\"references\":[]}"),
    ]);
    let found = check(dir.path()).unwrap();
    let count = |rel: &str| found.iter().filter(|v| v.path == rel).count();
    assert_eq!(count("tsconfig.base.json"), 0);
    assert_eq!(count("good/tsconfig.json"), 0);
    assert_eq!(count("root/tsconfig.json"), 0);
    assert_eq!(count("js/tsconfig.json"), 1);
    assert_eq!(count("off/tsconfig.json"), 2);
    assert_eq!(count("bare/tsconfig.json"), 5);
}

#[test]
fn config_excludes_paths_and_forbids_extensions() {
    let dir = repo(&[
        (
            "repo-policy.toml",
            "exclude = [\"vendor/\", \"one.rs\"]\nforbid_extensions = [\"mjs\"]\n",
        ),
        ("vendor/a.rs", "// x\n"),
        ("one.rs", "// x\n"),
        ("vendored.rs", "// x\n"),
        ("a.mjs", "export const a = 1;\n"),
    ]);
    let mut paths: Vec<String> = check(dir.path())
        .unwrap()
        .into_iter()
        .map(|v| v.path)
        .collect();
    paths.sort();
    assert_eq!(paths, ["a.mjs", "vendored.rs"]);
    fs::write(dir.path().join("repo-policy.toml"), "exlude = []\n").unwrap();
    assert!(check(dir.path()).is_err());
}

#[test]
fn stripping_keeps_layout_and_code() {
    assert_eq!(
        stripped(
            "a.rs",
            "//! top\n\nuse a::b; // why\n\n// gone\n\nfn c() {\n    // gone\n    d(/* e */ 1);\n    let s = \"\n\n\n// kept\n\";\n}\n"
        ),
        "use a::b;\n\nfn c() {\n    d( 1);\n    let s = \"\n\n\n// kept\n\";\n}\n"
    );
    assert_eq!(
        stripped(
            "a.tsx",
            "export const a = (\n  <p>\n    {/* gone */}\n    text\n  </p>\n);\n"
        ),
        "export const a = (\n  <p>\n    text\n  </p>\n);\n"
    );
    assert_eq!(stripped("a.toml", "# x\na = 1 # y\n"), "a = 1\n");
}

#[test]
fn comments_that_carry_behaviour_are_refused() {
    let help =
        "#[derive(Debug, clap::Parser)]\nstruct A {\n    /// shown in --help\n    b: u8,\n}\n";
    assert!(refused("a.rs", help).contains("help"));
    let doctest = "/// ```\n/// assert!(true);\n/// ```\nfn a() {}\n";
    assert!(refused("a.rs", doctest).contains("doctest"));
    assert!(refused("a.ts", "// @ts-expect-error\nexport const a: 1 = 2;\n").contains("line 1"));
    assert!(!refused("a.ts", "export const = ;\n").is_empty());
    let page = "<body>\n<!--JS_ENTRY-->\n</body>\n";
    assert!(refused("index.html", page).contains("line 2 looks like a placeholder"));
    let prose = "<body>\n<!-- the app mounts here -->\n</body>\n";
    assert_eq!(stripped("index.html", prose), "<body>\n</body>\n");
}

#[test]
fn naming_the_language_is_not_running_it() {
    let snake = SNAKE.trim_end_matches('3');
    let dir = repo(&[
        (
            "a.ts",
            &format!(
                "export const a = [\"{snake}\"];\nexport const b = () => import(\"langs/{snake}\");\n"
            ),
        ),
        ("b.ts", &format!("spawn(\"{SNAKE}\", [\"x\"]);\n")),
        ("c.ts", &format!("await sh(`{SNAKE} -c \"1\"`);\n")),
        ("image/Dockerfile", &format!("RUN install {snake}\n")),
        ("repo-policy.toml", "allow_python = [\"image/\"]\n"),
    ]);
    let mut paths: Vec<String> = check(dir.path())
        .unwrap()
        .into_iter()
        .map(|v| v.path)
        .collect();
    paths.sort();
    assert_eq!(paths, ["b.ts", "c.ts"]);
}

#[test]
fn applied_migrations_are_never_rewritten() {
    let text = concat!("SELECT 1;\n-", "- x\n");
    assert!(refused("server/migrations/0001_a.sql", text).contains("checksum"));
    assert_eq!(stripped("seed.sql", text), "SELECT 1;\n");
}

fn problems(dir: &Path) -> Vec<String> {
    check(dir)
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_tree_without_git_is_checked_with_the_same_ignore_rules() {
    let dir = repo(&[
        (".gitignore", "generated/\n"),
        ("src/a.rs", "// planted\n"),
        ("generated/b.rs", "// ignored\n"),
        ("web/node_modules/pkg/index.js", "// installed\n"),
        ("target/debug/c.rs", "// built\n"),
    ]);
    fs::remove_dir_all(dir.path().join(".git")).unwrap();
    assert_eq!(problems(dir.path()), ["src/a.rs:1: comments are forbidden"]);
}

#[test]
fn committed_packages_are_rejected_once_per_folder() {
    let dir = repo(&[
        ("tests/node_modules/one/index.js", "// theirs\n"),
        ("tests/node_modules/two/index.js", "// theirs\n"),
        ("src/a.rs", "fn main() {}\n"),
    ]);
    assert_eq!(
        problems(dir.path()),
        ["tests/node_modules: installed packages must not be committed"]
    );
}

#[test]
fn a_build_reruns_for_edited_and_newly_added_files() {
    let dir = repo(&[
        ("src/a.rs", "fn main() {}\n"),
        (".gitignore", "out/\n"),
        ("out/b", ""),
    ]);
    let root = dir.path();
    let paths = watched(root).unwrap();
    assert!(paths.contains(&root.join("src/a.rs")));
    assert!(paths.contains(&root.join(".git/index")));
    assert!(!paths.contains(&root.join("out/b")));
    fs::remove_dir_all(root.join(".git")).unwrap();
    assert_eq!(
        watched(root).unwrap(),
        [root.join(".gitignore"), root.join("src/a.rs")]
    );
}

#[test]
fn comments_inside_embedded_statements_are_found() {
    let plain = "const A: &str = \"SELECT 1\n  -- why\n  FROM t WHERE a='--';\";\n";
    assert_eq!(lines("a.rs", plain), [2]);
    let raw = "const A: &str = r#\"\n  CREATE TABLE t(a) /* why */;\"#;\n";
    assert_eq!(lines("a.rs", raw), [2]);
    assert!(refused("a.rs", plain).contains("change the code"));
    let prose =
        "const A: &str = \"Use -- to stop options\";\nconst B: &str = \"SELECT a->>'$.b--c'\";\n";
    assert!(lines("a.rs", prose).is_empty());
}
