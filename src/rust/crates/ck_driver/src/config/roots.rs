//! The fixed keys of a `config` block, checked against the schema the stdlib
//! writes down: `record Config` in `Config.ckh`.
//!
//! ```ck
//! record Config<Measured> {
//!   init: Fn() -> Measured,
//!   main: Fn() -> Int,
//!   instances: List<Tuple<TypeRef, Int>>,
//! }
//! ```
//!
//! The `Fn`-typed keys are the roots, and this module checks their values. The
//! data key `instances` is only checked for being declared here; the loader
//! reads its rows (`ck_load::program`).
//!
//! Two passes, split by what each needs:
//!
//! - [`check`] runs with name resolution. A key must be a field of
//!   `record Config` (**E0609**), its value a `Module::fn` path (**E0612**)
//!   naming a function the closure declares (**E0610**).
//! - [`root_signature_diagnostics`] runs in the type stage, where the checker's
//!   lifted signatures and field types exist. The named function's signature
//!   must be the field's `Fn` type: the same parameters and the same return
//!   type, compared as `ck_types::Ty` (**E0611**).
//!
//! **What is read specially.** The language types a `Fn`-valued record field
//! and a bare function name in value position (cell `fn_type_as_record_field`),
//! so the lifted field types ARE the check. Three readings are this module's
//! own. A config value is never lowered (a `Fn` has no runtime
//! representation), so the fields are compared, never constructed. The schema
//! is found by name, `Config::Config`, the way the floor's modules are. And
//! `Measured`, the record's type parameter, is not instantiated at a use site:
//! it stands for "a record the entry project's `project.ck` declares", which no
//! type can say, and the lift leaves a type parameter inside a `Fn` type
//! unresolved (a record literal over such a field is E0706, "cannot determine
//! type argument"). So a field answering a type parameter is read off the
//! schema's declaration, and the named fn's lifted return type must be a
//! record declared in the module `Project`, the entry's `project.ck`.

use std::path::Path;

use ck_diag::Diagnostic;
use ck_hir::{FnId, Interner, ItemRef};
use ck_load::{LoadedKind, LoadedProject};
use ck_resolve::LinkedProject;
use ck_syntax::{ConfigEntry, DeclHead, child_nodes, written_text};
use ck_types::{FieldTypeTable, SignatureTable, Ty};

use super::{DEFAULT_ENV, ProjectConfig};

/// The schema's module and record: `Config::Config`.
const SCHEMA: &str = "Config";

/// E0609 / E0612 / E0610 over the app's merged config. Every WRITTEN key is
/// checked, so an unknown key in an overridden file is still refused; only the
/// entry that holds for a key is resolved.
pub(crate) fn check(
    loaded: &LoadedProject,
    app_root: &Path,
    linked: &LinkedProject,
    interner: &mut Interner,
) -> Vec<Diagnostic> {
    let config = ProjectConfig::read(loaded, app_root, DEFAULT_ENV);
    if config.written.is_empty() {
        return Vec::new();
    }
    let fields = schema(loaded);
    let names: Vec<String> = fields.iter().map(|f| f.name.clone()).collect();
    let roots: Vec<&String> = fields.iter().filter(|f| f.is_fn).map(|f| &f.name).collect();
    let mut out = Vec::new();
    for entry in &config.written {
        if !names.contains(&entry.key) {
            out.push(unknown_key(entry, &names));
        }
    }
    for entry in config.effective.iter().filter(|e| roots.contains(&&e.key)) {
        match entry.path.as_deref() {
            Some([module, func]) => {
                if named_fn(linked, interner, module, func).is_none() {
                    out.push(missing_fn(entry, module, func));
                }
            }
            _ => out.push(not_a_fn_path(entry)),
        }
    }
    out
}

/// E0611: each resolvable root's lifted signature against its field's `Fn`.
pub(crate) fn root_signature_diagnostics(
    loaded: &LoadedProject,
    app_root: &Path,
    linked: &LinkedProject,
    signatures: &SignatureTable,
    field_types: &FieldTypeTable,
    interner: &mut Interner,
) -> Vec<Diagnostic> {
    let config = ProjectConfig::read(loaded, app_root, DEFAULT_ENV);
    let Some(record) = schema_record(linked, interner) else {
        return Vec::new();
    };
    let lifted: Vec<(String, Option<Ty>)> = interner
        .record_fields(record)
        .iter()
        .map(|&f| {
            let name = interner.resolve(interner.field_data(f).name).to_owned();
            (name, field_types.type_of(f).cloned())
        })
        .collect();
    let mut out = Vec::new();
    for field in schema(loaded).into_iter().filter(|f| f.is_fn) {
        let Some(entry) = config.entry(&field.name) else {
            continue;
        };
        let Some([module, func]) = entry.path.as_deref() else {
            continue; // E0612, already reported.
        };
        let Some(sig) =
            named_fn(linked, interner, module, func).and_then(|id| signatures.fn_signature(id))
        else {
            continue; // E0610, already reported.
        };
        let why = if field.answers_param {
            if sig.params.len() != field.arity {
                Some("takes other parameters".to_owned())
            } else if is_manifest_record(loaded, &sig.ret, interner) {
                None
            } else {
                Some("does not answer a record declared in `project.ck`".to_owned())
            }
        } else {
            match lifted.iter().find(|(n, _)| *n == field.name) {
                Some((_, Some(Ty::Fn { params, .. }))) if sig.params != *params => {
                    Some("takes other parameters".to_owned())
                }
                Some((_, Some(Ty::Fn { ret, .. }))) if sig.ret != **ret => Some(format!(
                    "answers `{}`",
                    ck_types::display(&sig.ret, interner)
                )),
                _ => None,
            }
        };
        if let Some(why) = why {
            out.push(wrong_signature(entry, &field.written, &why));
        }
    }
    out
}

/// One field of `record Config`, as its declaration writes it.
struct SchemaField {
    name: String,
    /// The field's type as written, `Fn() -> Int`, for diagnostics.
    written: String,
    /// Whether the `Fn` answers one of the record's own type parameters.
    answers_param: bool,
    /// How many parameters the written `Fn` takes.
    arity: usize,
    /// Whether the field is a `Fn` type: a root naming a function, rather than
    /// data the loader reads.
    is_fn: bool,
}

/// The stdlib's `record Config`, read off its declaration. Empty when the
/// closure carries no schema; every key is then unknown.
fn schema(loaded: &LoadedProject) -> Vec<SchemaField> {
    loaded
        .module_files()
        .filter(|f| f.module_name() == Some(SCHEMA))
        .find_map(|f| {
            child_nodes(&f.tree).find_map(|n| match DeclHead::from_node(n) {
                Some(DeclHead::Record(r)) if r.name()?.text(&f.src) == SCHEMA => {
                    let params: Vec<String> = r
                        .generic_params()
                        .iter()
                        .map(|p| p.name().text(&f.src).to_owned())
                        .collect();
                    let fields = r.fields().filter_map(|field| {
                        let ty = field.ty()?;
                        let ret = ty.fn_return_type().map(|t| written_text(t.node(), &f.src));
                        Some(SchemaField {
                            name: field.name()?.text(&f.src).to_owned(),
                            written: written_text(ty.node(), &f.src),
                            answers_param: ret.is_some_and(|r| params.contains(&r)),
                            arity: ty.fn_param_types().len(),
                            is_fn: ty.is_fn(),
                        })
                    });
                    Some(fields.collect())
                }
                _ => None,
            })
        })
        .unwrap_or_default()
}

/// The schema record's type id, through the linker.
fn schema_record(linked: &LinkedProject, interner: &mut Interner) -> Option<ck_hir::TypeId> {
    let module = linked.modules.module(interner.intern(SCHEMA))?;
    let entry = linked
        .modules
        .scope(module)?
        .lookup(interner.intern(SCHEMA))?;
    match entry.item {
        ItemRef::Type(id) => Some(id),
        _ => None,
    }
}

/// The function `module::func` names, through the linker.
fn named_fn(
    linked: &LinkedProject,
    interner: &mut Interner,
    module: &str,
    func: &str,
) -> Option<FnId> {
    let module = linked.modules.module(interner.intern(module))?;
    let entry = linked
        .modules
        .scope(module)?
        .lookup(interner.intern(func))?;
    match entry.item {
        ItemRef::Fn(id) => Some(id),
        _ => None,
    }
}

/// Whether `ret` is a record the entry project's `project.ck` declares: the
/// reading of `Measured`. Through the checker's own `Ty`, now that the
/// manifest is the module `Project`: the record's declaration span lies in
/// the one file the loader linked as that module.
fn is_manifest_record(loaded: &LoadedProject, ret: &Ty, interner: &Interner) -> bool {
    let Ty::Nominal { id, .. } = ret else {
        return false;
    };
    let file = interner.type_data(*id).span.file;
    interner.is_record(*id)
        && loaded
            .files
            .get(file.0 as usize)
            .is_some_and(|f| f.kind == LoadedKind::Project)
}

/// **E0609** — a key `record Config` does not declare.
fn unknown_key(entry: &ConfigEntry, fields: &[String]) -> Diagnostic {
    let known = if fields.is_empty() {
        "the closure carries no `record Config` (the stdlib's `Config.ckh`)".to_owned()
    } else {
        let names: Vec<String> = fields.iter().map(|f| format!("`{f}`")).collect();
        format!("the schema `record Config` declares {}", names.join(", "))
    };
    Diagnostic::error(
        "E0609",
        format!(
            "`{}` is not a config key: {known}. A provider binding is written \
             `Effect <- Provider`, not `key: value`",
            entry.key
        ),
        entry.key_span,
    )
}

/// **E0612** — a root's value is not a `Module::fn` path.
fn not_a_fn_path(entry: &ConfigEntry) -> Diagnostic {
    Diagnostic::error(
        "E0612",
        format!(
            "`{}` names a function, written `Module::fn`; this value is not one",
            entry.key
        ),
        entry.value_span,
    )
}

/// **E0610** — the named function does not exist.
fn missing_fn(entry: &ConfigEntry, module: &str, func: &str) -> Diagnostic {
    Diagnostic::error(
        "E0610",
        format!(
            "`{}: {module}::{func}` names no function: the closure has no module `{module}` \
             declaring a `fn {func}`",
            entry.key
        ),
        entry.value_span,
    )
}

/// **E0611** — the named function's signature is not the field's `Fn` type.
fn wrong_signature(entry: &ConfigEntry, want: &str, why: &str) -> Diagnostic {
    Diagnostic::error(
        "E0611",
        format!(
            "`{}` must name a `{want}` (the schema `record Config`), and this function {why}",
            entry.key
        ),
        entry.value_span,
    )
}
