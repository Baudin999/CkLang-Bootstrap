//! How the loader parses a page that may hold a `config { … }` block, and the
//! two facts about a block that need the text the parser lacks (owner rulings,
//! 2026-09-29). The block itself is read by `ck_syntax::read_config`.

use std::path::Path;

use ck_diag::Diagnostic;
use ck_lex::LexOutput;
use ck_parser::{ParseOutput, parse, parse_config};
use ck_span::FileId;

use crate::LoadedKind;

/// The environment whose `config.{env}.ck` overrides `project.ck`. Fixed to
/// `dev` for the bootstrap; selecting another (`CK_ENV`, `ckc run --env`) is
/// DESIGNED, and this constant is the one place it would be derived.
pub const DEFAULT_ENV: &str = "dev";

/// Parse one page: a `config.{env}.ck` by the config-file entry (blocks and
/// nothing else, no `mod` header), every other page as a module. Either way
/// the page's `config` blocks are then checked by [`block_diagnostics`].
pub(crate) fn parse_page(
    file: FileId,
    lexed: LexOutput,
    kind: LoadedKind,
    path: &Path,
    src: &str,
) -> ParseOutput {
    let mut parsed = if kind == LoadedKind::Config {
        parse_config(file, lexed)
    } else {
        parse(file, lexed)
    };
    let may_configure = kind == LoadedKind::Config || path.ends_with("project.ck");
    let diags = block_diagnostics(&parsed.tree, src, may_configure);
    parsed.diagnostics.extend(diags);
    parsed
}

/// The diagnostics a page's config blocks draw that the text-free parser
/// cannot raise. `allowed` says whether this page may hold a block at all:
/// `project.ck` and `config.{env}.ck` may, every other page may not.
///
/// - **E0013** — the block's head is not the word `config`. The parser
///   recognized `Ident {` by shape; any other word there is the same
///   "unexpected token at top level" it always was.
/// - **E0613** — a `config` block on a page that is not a project's
///   configuration. It would configure nothing, and a declaration that
///   silently does nothing is refused.
#[must_use]
pub fn block_diagnostics(
    tree: &ck_syntax::SyntaxNode,
    src: &str,
    allowed: bool,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (word, span) in ck_syntax::config_heads(tree, src) {
        if word != "config" {
            let msg = "unexpected token at top level (expected a declaration keyword)";
            out.push(Diagnostic::error("E0013", msg, span));
        } else if !allowed {
            out.push(Diagnostic::error(
                "E0613",
                "a `config` block belongs in `project.ck` (the project's defaults) or in a \
                 `config.{env}.ck` (one environment's overrides); on any other page it would \
                 configure nothing",
                span,
            ));
        }
    }
    out
}
