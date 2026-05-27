//! Slice N5 — header/impl matching.
//!
//! [`check_header_impl`] cross-checks one regular module's public header
//! (`Name.ckh`) against its impl (`Name.ck`), closing per-module resolution: the
//! `.ckh` *is* the visibility contract, so this check *is* the enforcement of it
//! (`docs/impl/resolution/N5-header-impl-matching.md`). It runs inside the
//! [linker](crate::link), after a module's two files are grouped and merged into
//! one [`ModuleScope`](ck_hir::ModuleScope), and folds its diagnostics into the
//! linker's so the harness surfaces them with no extra pass.
//!
//! Only `fn` declarations are split across the two files — a function's
//! signature lives in the header, its body in the impl (`docs/modules.md`). A
//! `record` / `data` / `const` lives *wholly* in one file (header → public,
//! impl → private) and is never paired, so it is not checked here. Two
//! diagnostics result:
//!
//! - **E0401** — a header `fn` signature the impl never bodies.
//! - **E0403** — a header `fn` and its impl body whose signatures disagree,
//!   carrying both shapes as a self-contained diff.
//!
//! There is **no E0402.** The producer-side "an impl declaration that should be
//! public is missing from the header" idea the slice once reserved a code for
//! does not exist under CkLang's purely-structural visibility: an impl-only
//! declaration is simply *private*, never an error in itself (`docs/modules.md`
//! enforcement rule 2). The companion check — *referencing* a private
//! declaration from another module — is a reference-resolution failure, raised
//! at the call site as **E0302** ([`crate::paths`]), whose message names the
//! remedy (declare it in the header). N5 is therefore the two producer-side
//! contract checks only.

use std::collections::HashMap;

use ck_diag::Diagnostic;
use ck_hir::{Interner, Symbol};
use ck_span::Span;
use ck_syntax::{DeclHead, SyntaxNode};

use crate::{ModuleFile, child_nodes};

/// One `fn` declaration's identity for header/impl matching: its interned name,
/// the span of its name token (the diagnostic anchor), and its structural
/// [signature shape](ck_syntax::FnDecl::signature_shape).
struct FnSig {
    name: Symbol,
    name_span: Span,
    shape: String,
}

/// Cross-check a module's header against its impl (slice N5), returning the
/// E0401 / E0403 diagnostics it raises.
///
/// `header` / `impl_` are the module's two files, each `None` when that file is
/// absent. The cases:
///
/// - **No header.** A lone `.ck` has no public surface; every declaration is
///   private and there is nothing to cross-check.
/// - **Header, no impl.** The *file-level* half of the contract — a `.ckh` with
///   no `.ck` to body it — is **E0404**, raised by the loader
///   (`docs/impl/08-diagnostics.md`). N5 owns only the per-declaration check, so
///   it stays silent rather than firing E0401 for every signature.
/// - **Both.** Each header `fn` must have an impl body (else E0401) with a
///   matching signature shape (else E0403).
pub(crate) fn check_header_impl(
    header: Option<ModuleFile<'_>>,
    impl_: Option<ModuleFile<'_>>,
    interner: &mut Interner,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let Some(header) = header else {
        return diags;
    };
    let header_fns = collect_fn_sigs(header.tree, header.src, interner);
    let Some(impl_) = impl_ else {
        return diags;
    };
    let impl_fns = collect_fn_sigs(impl_.tree, impl_.src, interner);
    let impl_by_name: HashMap<Symbol, &FnSig> =
        impl_fns.iter().map(|sig| (sig.name, sig)).collect();

    for h in &header_fns {
        match impl_by_name.get(&h.name) {
            // The header declares the signature; the impl never bodies it.
            None => diags.push(header_without_impl(interner.resolve(h.name), h.name_span)),
            // Bodied, but the impl's signature diverged from the published one.
            Some(i) if i.shape != h.shape => diags.push(signature_mismatch(
                interner.resolve(h.name),
                i.name_span,
                &h.shape,
                &i.shape,
            )),
            Some(_) => {}
        }
    }
    diags
}

/// Collect every top-level `fn` declaration in one file as an [`FnSig`].
/// Records / data / consts are excluded — they are never split across header
/// and impl, so they have no counterpart to match.
fn collect_fn_sigs(tree: &SyntaxNode, src: &str, interner: &mut Interner) -> Vec<FnSig> {
    let mut out = Vec::new();
    for node in child_nodes(tree) {
        let Some(DeclHead::Fn(f)) = DeclHead::from_node(node) else {
            continue;
        };
        // A nameless `fn` was already diagnosed by the parser; skip it.
        let Some(name) = f.name() else {
            continue;
        };
        out.push(FnSig {
            name: interner.intern(name.text(src)),
            name_span: name.span,
            shape: f.signature_shape(src),
        });
    }
    out
}

/// **E0401** — a header `fn` signature with no matching body in the impl. The
/// primary points at the header declaration: the fix is to body it in the impl
/// or drop it from the header.
fn header_without_impl(name: &str, header_span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0401",
        format!(
            "`{name}` is declared in the header but has no body in the impl — \
             add a `fn {name}` body to the impl, or remove it from the header"
        ),
        header_span,
    )
}

/// **E0403** — a header `fn` and its impl body declare different signatures.
/// The message carries both shapes as a self-contained diff: the header sits in
/// a different file from the impl, and cross-file secondary labels wait for the
/// richer rendering tracked in `docs/impl/08-diagnostics.md`.
fn signature_mismatch(
    name: &str,
    impl_span: Span,
    header_shape: &str,
    impl_shape: &str,
) -> Diagnostic {
    Diagnostic::error(
        "E0403",
        format!(
            "`{name}` signature in the impl does not match the header — \
             header declares `{name}{header_shape}`, impl declares `{name}{impl_shape}`"
        ),
        impl_span,
    )
}

#[cfg(test)]
mod tests {
    use crate::{FileRole, ModuleFile, link_project};
    use ck_hir::Interner;
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;
    use ck_syntax::SyntaxNode;

    /// Parse one file's source into a tree on `file`.
    fn tree_of(file: u32, src: &str) -> SyntaxNode {
        parse(FileId(file), lex(FileId(file), src)).tree
    }

    /// Link a header (`.ckh`) and impl (`.ck`) pair and return the linker's
    /// diagnostics — the pipeline the harness runs, minimised to two files.
    /// Header pages carry bodies because the v0 parser has no header mode
    /// (`docs/impl/08-diagnostics.md`); only the page *role* marks them public.
    fn link(header: &str, impl_: &str) -> (Vec<ck_diag::Diagnostic>, String, String) {
        let (ht, it) = (tree_of(0, header), tree_of(1, impl_));
        let mut interner = Interner::new();
        let out = link_project(
            [
                ModuleFile {
                    tree: &ht,
                    src: header,
                    role: FileRole::Header,
                },
                ModuleFile {
                    tree: &it,
                    src: impl_,
                    role: FileRole::Impl,
                },
            ],
            &mut interner,
        );
        (out.diagnostics, header.to_string(), impl_.to_string())
    }

    #[test]
    fn header_fn_without_impl_body_fires_e0401() {
        // `Geo.ckh` exposes `area` and `perimeter`; `Geo.ck` bodies only `area`.
        let header = "mod Geo\n\nfn area() -> Int { 0 }\n\nfn perimeter() -> Int { 0 }\n";
        let impl_ = "mod Geo\n\nfn area() -> Int { 0 }\n";
        let (diags, h, _) = link(header, impl_);
        assert_eq!(diags.len(), 1, "{diags:?}");
        let diag = &diags[0];
        assert_eq!(diag.code, "E0401");
        // The primary points into the *header* file at `perimeter`.
        assert_eq!(diag.span.file, FileId(0));
        let at = &h[diag.span.start.to_usize()..diag.span.end.to_usize()];
        assert_eq!(at, "perimeter");
    }

    #[test]
    fn header_impl_signature_divergence_fires_e0403() {
        // Same name, different parameter type: a structural-shape mismatch.
        let header = "mod M\n\nfn f(n: Int) -> Int { 0 }\n";
        let impl_ = "mod M\n\nfn f(n: Float) -> Int { 0 }\n";
        let (diags, _, i) = link(header, impl_);
        assert_eq!(diags.len(), 1, "{diags:?}");
        let diag = &diags[0];
        assert_eq!(diag.code, "E0403");
        // The primary points into the *impl* file (the side that diverged).
        assert_eq!(diag.span.file, FileId(1));
        let at = &i[diag.span.start.to_usize()..diag.span.end.to_usize()];
        assert_eq!(at, "f");
        assert!(
            diag.message.contains("( n : Int ) -> Int")
                && diag.message.contains("( n : Float ) -> Int"),
            "carries both shapes as a diff: {}",
            diag.message
        );
    }

    #[test]
    fn matching_header_and_impl_is_clean() {
        // Identical signatures (body aside, and whitespace aside) → no N5 error.
        let header = "mod M\n\nfn f(n: Int) -> Int { 0 }\n";
        let impl_ = "mod M\n\nfn f(n:   Int)->Int { n + n }\n";
        let (diags, _, _) = link(header, impl_);
        assert!(diags.is_empty(), "{diags:?}");
    }

    #[test]
    fn impl_only_declaration_is_not_an_error() {
        // `helper` is bodied only in the impl, never in the header → private,
        // not E0401. Only header signatures oblige an impl body.
        let header = "mod M\n\nfn api() -> Int { 0 }\n";
        let impl_ = "mod M\n\nfn api() -> Int { helper() }\n\nfn helper() -> Int { 1 }\n";
        let (diags, _, _) = link(header, impl_);
        assert!(diags.is_empty(), "{diags:?}");
    }

    #[test]
    fn header_with_no_impl_file_is_silent_at_n5() {
        // A `.ckh` with no `.ck` is the *file-level* contract violation (E0404,
        // the loader's); N5 fires no per-declaration E0401.
        let header = "mod M\n\nfn f() -> Int { 0 }\n";
        let ht = tree_of(0, header);
        let mut interner = Interner::new();
        let out = link_project(
            [ModuleFile {
                tree: &ht,
                src: header,
                role: FileRole::Header,
            }],
            &mut interner,
        );
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    }

    #[test]
    fn non_fn_header_declarations_need_no_impl() {
        // A header `record` / `const` is complete on its own — it lives wholly
        // in the header, so it is never an E0401 even with an impl present.
        let header = "mod M\n\nrecord R { x: Int }\n\nconst K: Int = 1;\n\nfn f() -> Int { 0 }\n";
        let impl_ = "mod M\n\nfn f() -> Int { 0 }\n";
        let (diags, _, _) = link(header, impl_);
        assert!(diags.is_empty(), "{diags:?}");
    }
}
