//! The fixed keys of a `config` block, checked against the schema the stdlib
//! writes down: `record Config` in `Config.ckh`.
//!
//! ```ck
//! record Config<Measured> {
//!   init: Fn() -> Measured,
//!   main: Fn() -> Int,
//! }
//! ```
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
//! unresolved. So a field answering a type parameter is read off the schema's
//! declaration, and until the manifest is a module code can name, the rule
//! reads the WRITTEN return type: `Project::R`, `R` a record in `project.ck`.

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
    let fields: Vec<String> = schema(loaded).into_iter().map(|f| f.name).collect();
    let mut out = Vec::new();
    for entry in &config.written {
        if !fields.contains(&entry.key) {
            out.push(unknown_key(entry, &fields));
        }
    }
    for entry in config.effective.iter().filter(|e| fields.contains(&e.key)) {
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
    for field in schema(loaded) {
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
            } else if answers_a_manifest_record(loaded, app_root, module, func) {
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

/// Whether `module::func`'s WRITTEN return type is `Project::R` for a record
/// `R` the entry project's `project.ck` declares.
fn answers_a_manifest_record(
    loaded: &LoadedProject,
    app_root: &Path,
    module: &str,
    func: &str,
) -> bool {
    let manifest_path = app_root.join("project.ck");
    let Some(manifest) = loaded
        .files
        .iter()
        .find(|f| f.kind == LoadedKind::Manifest && f.path == manifest_path)
    else {
        return false;
    };
    let records: Vec<&str> = child_nodes(&manifest.tree)
        .filter_map(|n| match DeclHead::from_node(n) {
            Some(DeclHead::Record(r)) => Some(r.name()?.text(&manifest.src)),
            _ => None,
        })
        .collect();
    let written = loaded
        .module_files()
        .filter(|f| {
            matches!(f.kind, LoadedKind::Module { is_header: false })
                && f.module_name() == Some(module)
        })
        .find_map(|f| {
            child_nodes(&f.tree).find_map(|n| match DeclHead::from_node(n) {
                Some(DeclHead::Fn(d)) if d.name()?.text(&f.src) == func => {
                    Some(written_text(d.return_type()?.node(), &f.src))
                }
                _ => None,
            })
        });
    written
        .as_deref()
        .and_then(|w| w.strip_prefix("Project::"))
        .is_some_and(|r| records.contains(&r))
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
