//! Field `= default` initializer resolution (records.md · field defaults).
//!
//! A `record` field may declare a `= default` value; the shared field
//! production also *accepts* one on a `trait` field and a `data` variant
//! payload field, where it has no meaning. This walk, driven once per
//! declaration from [`crate::bodies::resolve_module_bodies`], routes the two
//! cases:
//!
//! - a **record** field default is resolved as a self-contained body (module
//!   scope, no parameters — the `const`-initializer pattern) into the
//!   span-keyed `field_defaults` side-channel, where TY6 type-checks it;
//! - a **trait** field or **data** variant payload field default is rejected
//!   with **E0308** rather than silently dropped.
//!
//! Actor `state` field defaults flow through the same side-channel, but are
//! resolved inside [`crate::actors`] (they need the per-actor item scope), not
//! here.

use ck_diag::Diagnostic;
use ck_hir::{Interner, ModuleScope};
use ck_span::Span;
use ck_syntax::{DeclHead, RecordField};
use std::collections::BTreeMap;

use crate::bodies::{BodyResolver, ResolvedBody};
use crate::{ProjectEffectTable, ProjectModuleTable};

/// Route one declaration's field defaults: resolve a `record`'s into
/// `field_defaults`; reject a `trait` / `data` field default with E0308. Other
/// declaration kinds carry no field defaults.
#[allow(clippy::too_many_arguments)]
// Reason: a record field default resolves exactly like a `const` initializer,
// so it needs the same scope / project-table / interner handles the body
// resolver takes; bundling them would only move the unpacking inward.
pub(crate) fn resolve_decl_field_defaults(
    decl: DeclHead<'_>,
    src: &str,
    scope: &ModuleScope,
    modules: &ProjectModuleTable,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
    field_defaults: &mut BTreeMap<Span, ResolvedBody>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match decl {
        DeclHead::Record(d) => resolve_record_field_defaults(
            d.fields(),
            src,
            scope,
            modules,
            effects,
            interner,
            field_defaults,
            diagnostics,
        ),
        DeclHead::Trait(d) => reject_field_defaults(d.fields(), src, diagnostics),
        DeclHead::Data(d) => {
            for variant in d.variants() {
                reject_field_defaults(variant.named_payload_fields(), src, diagnostics);
            }
        }
        _ => {}
    }
}

/// Resolve every `record` field's `= default` initializer as a self-contained
/// body against the module `scope`, keyed by the default value expression's span
/// in `field_defaults`. A field with no default contributes nothing.
#[allow(clippy::too_many_arguments)]
// Reason: the same scope / project-table / interner handles as
// `resolve_decl_field_defaults` above, passed straight through per field.
fn resolve_record_field_defaults<'a>(
    fields: impl Iterator<Item = RecordField<'a>>,
    src: &str,
    scope: &ModuleScope,
    modules: &ProjectModuleTable,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
    field_defaults: &mut BTreeMap<Span, ResolvedBody>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for field in fields {
        if let Some(value) = field.value() {
            let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
            resolver.resolve_expr(value);
            field_defaults.insert(value.span, resolver.finish(diagnostics));
        }
    }
}

/// Reject a `= default` on a field where it has no meaning — a `trait` field (a
/// requirement on implementors) or a `data` variant payload field (constructed
/// by the variant constructor). Emits **E0308** per offending field, primary on
/// the default expression, secondary on the field name.
fn reject_field_defaults<'a>(
    fields: impl Iterator<Item = RecordField<'a>>,
    src: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for field in fields {
        let Some(value) = field.value() else {
            continue;
        };
        let mut diag = Diagnostic::error(
            "E0308",
            "a `= default` value is not allowed on this field — defaults belong to \
             `record` fields (and actor `state` fields) only",
            value.span,
        );
        if let Some(name) = field.name() {
            let name_text = name.text(src).to_string();
            diag = diag.with_label(name.span, format!("field `{name_text}` declared here"));
        }
        diagnostics.push(diag);
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        FileRole, ModuleFile, ProjectEffectTable, ResolvedModule, link_project,
        resolve_module_bodies,
    };
    use ck_hir::Interner;
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;

    fn resolve(src: &str) -> ResolvedModule {
        let file = FileId(0);
        let parsed = parse(file, lex(file, src));
        let mut interner = Interner::new();
        let linked = link_project(
            [ModuleFile {
                tree: &parsed.tree,
                src,
                role: FileRole::Impl,
            }],
            &mut interner,
        );
        assert!(linked.diagnostics.is_empty(), "{:?}", linked.diagnostics);
        let (_, scope) = linked.modules.iter().next().expect("one linked module");
        let effects = ProjectEffectTable::default();
        resolve_module_bodies(
            &parsed.tree,
            src,
            scope,
            &linked.modules,
            &effects,
            &mut interner,
        )
    }

    #[test]
    fn record_field_default_lands_in_the_side_channel() {
        // The `= 0` default is resolved as a self-contained body keyed by its
        // value span, and does NOT consume a `bodies` slot (the fn-cursor arena
        // stays empty for a record-only module).
        let out = resolve("mod M\nrecord Counter { count: Int = 0 }\n");
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert_eq!(out.field_defaults.len(), 1, "one defaulted field");
        assert!(out.bodies.is_empty(), "defaults skip the fn-cursor arena");
    }

    #[test]
    fn record_field_default_resolves_names() {
        // A default referencing an undefined name surfaces E0301 from inside the
        // default body — proof it is a real resolved body, like a const.
        let out = resolve("mod M\nrecord Counter { count: Int = base }\n");
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0301");
    }

    #[test]
    fn trait_field_default_is_e0308() {
        let out = resolve("mod M\ntrait Named { name: String = \"anon\" }\n");
        let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&"E0308"), "codes={codes:?}");
        assert!(
            out.field_defaults.is_empty(),
            "a rejected default is not stored"
        );
    }

    #[test]
    fn data_variant_payload_default_is_e0308() {
        let out = resolve("mod M\ndata Msg { Auth { reason: String = \"none\" } }\n");
        let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&"E0308"), "codes={codes:?}");
    }
}
