use std::path::Path;

use oxc_allocator::Allocator;
use oxc_codegen::{Codegen, CodegenOptions, CommentOptions};
use oxc_parser::Parser;
use oxc_span::SourceType;

pub fn printed(path: &Path, src: &str) -> Result<String, String> {
    let allocator = Allocator::default();
    let kind = SourceType::from_path(path).map_err(|e| e.to_string())?;
    let done = Parser::new(&allocator, src, kind).parse();
    if !done.diagnostics.is_empty() {
        let first = done.diagnostics.first().map(ToString::to_string);
        return Err(first.unwrap_or_else(|| "unparseable".into()));
    }
    let options = CodegenOptions {
        comments: CommentOptions::disabled(),
        ..CodegenOptions::default()
    };
    Ok(Codegen::new()
        .with_options(options)
        .build(&done.program)
        .code)
}
