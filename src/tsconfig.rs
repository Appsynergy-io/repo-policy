use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

const ON: [&str; 6] = [
    "strict",
    "noUncheckedIndexedAccess",
    "exactOptionalPropertyTypes",
    "noImplicitReturns",
    "noImplicitOverride",
    "noFallthroughCasesInSwitch",
];

pub fn is_config(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.starts_with("tsconfig") && name.ends_with(".json")
}

pub fn problems(path: &Path) -> Vec<String> {
    let mut options = Map::new();
    if let Err(problem) = gather(path, &mut options, 0) {
        return vec![problem];
    }
    let solution = read(path).is_ok_and(|config| {
        config.get("references").is_some()
            && config
                .get("files")
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
    });
    if solution {
        return Vec::new();
    }
    let mut found: Vec<String> = ON
        .iter()
        .filter(|flag| options.get(**flag) != Some(&Value::Bool(true)))
        .map(|flag| format!("{flag} must be true"))
        .collect();
    if options.get("allowJs") == Some(&Value::Bool(true)) {
        found.push("allowJs must not be true".into());
    }
    let weakened = [
        "noImplicitAny",
        "strictNullChecks",
        "strictFunctionTypes",
        "strictBindCallApply",
        "strictPropertyInitialization",
        "useUnknownInCatchVariables",
        "alwaysStrict",
        "noImplicitThis",
    ];
    found.extend(
        weakened
            .iter()
            .filter(|flag| options.get(**flag) == Some(&Value::Bool(false)))
            .map(|flag| format!("{flag} must not be false")),
    );
    found
}

fn read(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    jsonc_parser::parse_to_serde_value(&text, &jsonc_parser::ParseOptions::default())
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "empty config".into())
}

fn gather(path: &Path, options: &mut Map<String, Value>, depth: usize) -> Result<(), String> {
    if depth > 8 {
        return Err("extends chain is too deep".into());
    }
    let config = read(path)?;
    let bases: Vec<&str> = match config.get("extends") {
        Some(Value::String(one)) => vec![one],
        Some(Value::Array(many)) => many.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    let dir = path.parent().unwrap_or(Path::new("."));
    for base in bases.into_iter().filter(|b| b.starts_with('.')) {
        let direct = dir.join(base);
        let target = if direct.is_file() {
            direct
        } else {
            dir.join(format!("{base}.json"))
        };
        gather(&target, options, depth + 1)?;
    }
    if let Some(Value::Object(own)) = config.get("compilerOptions") {
        options.extend(own.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    Ok(())
}
