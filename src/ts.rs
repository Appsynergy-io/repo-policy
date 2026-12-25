use std::ops::Range;

use swc_common::comments::SingleThreadedComments;
use swc_common::{BytePos, Span, Spanned};
use swc_ecma_ast::{EsVersion, JSXExpr, JSXExprContainer};
use swc_ecma_parser::lexer::Lexer;
use swc_ecma_parser::{EsSyntax, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

const START: BytePos = BytePos(1);

#[derive(Default)]
struct Empties(Vec<Range<usize>>);

impl Visit for Empties {
    fn visit_jsx_expr_container(&mut self, it: &JSXExprContainer) {
        if matches!(it.expr, JSXExpr::JSXEmptyExpr(_)) {
            self.0.push(range(it.span));
        }
        it.visit_children_with(self);
    }
}

fn range(span: Span) -> Range<usize> {
    let at = |pos: BytePos| pos.0.saturating_sub(START.0) as usize;
    at(span.lo)..at(span.hi)
}

fn syntax(rel: &str) -> Syntax {
    let extension = rel.rsplit_once('.').map_or("", |(_, e)| e);
    if matches!(extension, "ts" | "mts" | "cts" | "tsx") {
        Syntax::Typescript(TsSyntax {
            tsx: extension == "tsx",
            decorators: true,
            dts: rel.ends_with(".d.ts") || rel.ends_with(".d.mts") || rel.ends_with(".d.cts"),
            ..TsSyntax::default()
        })
    } else {
        Syntax::Es(EsSyntax {
            jsx: true,
            decorators: true,
            import_attributes: true,
            explicit_resource_management: true,
            ..EsSyntax::default()
        })
    }
}

pub fn comments(rel: &str, src: &str) -> Result<Vec<Range<usize>>, String> {
    let length = u32::try_from(src.len()).map_err(|_| "the file is too large")?;
    let input = StringInput::new(src, START, BytePos(START.0 + length));
    let kept = SingleThreadedComments::default();
    let lexer = Lexer::new(syntax(rel), EsVersion::latest(), input, Some(&kept));
    let mut parser = Parser::new_from(lexer);
    let program = parser.parse_program().map_err(|e| explain(src, &e))?;
    if let Some(first) = parser.take_errors().first() {
        return Err(explain(src, first));
    }
    let mut empties = Empties::default();
    program.visit_with(&mut empties);
    let (leading, trailing) = kept.borrow_all();
    let mut found: Vec<Range<usize>> = leading
        .values()
        .chain(trailing.values())
        .flatten()
        .map(|comment| {
            let span = range(comment.span);
            empties
                .0
                .iter()
                .find(|e| e.start <= span.start && span.end <= e.end)
                .cloned()
                .unwrap_or(span)
        })
        .collect();
    found.sort_by_key(|span| (span.start, span.end));
    found.dedup();
    Ok(found)
}

fn explain(src: &str, error: &swc_ecma_parser::error::Error) -> String {
    let at = range(error.span()).start.min(src.len());
    let line = src.bytes().take(at).filter(|b| *b == b'\n').count() + 1;
    format!("{} on line {line}", error.kind().msg())
}
