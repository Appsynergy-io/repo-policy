use std::ops::Range;
use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::{Expression, JSXExpression, JSXExpressionContainer};
use oxc_ast_visit::{Visit, walk};
use oxc_codegen::{Codegen, CodegenOptions, CommentOptions};
use oxc_parser::Parser;
use oxc_span::SourceType;

pub struct Parsed {
    pub comments: Vec<Range<usize>>,
    pub printed: String,
}

#[derive(Default)]
struct Empties(Vec<Range<usize>>);

impl<'a> Visit<'a> for Empties {
    fn visit_jsx_expression_container(&mut self, it: &JSXExpressionContainer<'a>) {
        if matches!(it.expression, JSXExpression::EmptyExpression(_)) {
            self.0.push(it.span.start as usize..it.span.end as usize);
        }
        walk::walk_jsx_expression_container(self, it);
    }

    fn visit_expression(&mut self, it: &Expression<'a>) {
        walk::walk_expression(self, it);
    }
}

pub fn parse(path: &Path, src: &str) -> Result<Parsed, String> {
    let allocator = Allocator::default();
    let kind = SourceType::from_path(path).map_err(|e| e.to_string())?;
    let done = Parser::new(&allocator, src, kind).parse();
    if !done.diagnostics.is_empty() {
        let first = done.diagnostics.first().map(ToString::to_string);
        return Err(first.unwrap_or_else(|| "unparseable".into()));
    }
    let mut empties = Empties::default();
    empties.visit_program(&done.program);
    let comments = done
        .program
        .comments
        .iter()
        .map(|c| {
            let span = c.span.start as usize..c.span.end as usize;
            empties
                .0
                .iter()
                .find(|e| e.start <= span.start && span.end <= e.end)
                .cloned()
                .unwrap_or(span)
        })
        .fold(Vec::new(), |mut all: Vec<Range<usize>>, span| {
            if all.last() != Some(&span) {
                all.push(span);
            }
            all
        });
    let options = CodegenOptions {
        comments: CommentOptions::disabled(),
        ..CodegenOptions::default()
    };
    let printed = Codegen::new()
        .with_options(options)
        .build(&done.program)
        .code;
    Ok(Parsed { comments, printed })
}
