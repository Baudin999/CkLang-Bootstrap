//! **E0736** (`docs/errors/E0736.md`) — the ONE cross-file check the loader
//! runs, once the whole project closure has loaded. Split from `loader.rs`
//! for the R3 file-LoC cap.

use std::collections::{BTreeMap, BTreeSet};

use ck_diag::Diagnostic;
use ck_span::{BytePos, Span};

use super::{LoadedFile, module_header_name};

/// Check every recorded [`SendSite`](crate::desugar::SendSite) across the
/// WHOLE closure against the project-wide "actor module → declared message
/// leaves" map, built off the [`MailboxSpec`](crate::desugar::MailboxSpec)
/// rows every actor-declaring file already carries (one row per
/// `receive<T>` slot, `crate::desugar`).
///
/// A single page's own desugar pass records what it resolved a send TO — the
/// target module and message leaf, off the payload's own qualified head —
/// but has no view of a DIFFERENT page's `receive<T>` slots to check it
/// against (`ck_load::desugar::rewrite::try_rewrite_send`'s doc). This is
/// where that cross-file knowledge exists, once every file of the closure
/// has loaded — the same two-phase shape `check_duplicate_receives` (E0737)
/// did NOT need (a duplicate `receive<T>` is a same-page fact).
///
/// A target module this closure never loaded as an actor is skipped: an
/// unknown or non-actor target already has its own honest diagnostic (a
/// `cannot find` from resolve, once the generated `ck_send_<leaf>` fails to
/// resolve against a module that never emitted one) — this check only
/// refuses a KNOWN actor's KNOWN gap.
pub(super) fn check_unhandled_sends(files: &[LoadedFile]) -> Vec<Diagnostic> {
    let mut receive_sets: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut declared_at: BTreeMap<&str, Span> = BTreeMap::new();
    for f in files {
        if f.actors.is_empty() {
            continue;
        }
        let Some((_, mod_span)) = module_header_name(&f.tree, &f.src) else {
            continue;
        };
        // An actor-declaring file always carries a `mod` header (the module
        // system requires one), so this reads the same name back borrowed
        // from `f.src` rather than the owned `String` `module_header_name`
        // just returned — the map's keys must outlive this loop.
        let module = f
            .module_name()
            .expect("actor-declaring file already carried a `mod` header above");
        declared_at.insert(module, mod_span);
        let set = receive_sets.entry(module).or_default();
        for mb in &f.mailboxes {
            // The SAME leaf derivation the expansion named the slot's send fn
            // by (`crate::desugar::msg_name`) — a second `rsplit("::")` here
            // would be a second law, and it cut inside a generic argument list.
            set.insert(crate::desugar::msg_name::msg_leaf(&mb.message));
        }
    }
    let mut out = Vec::new();
    for f in files {
        for site in &f.send_sites {
            let Some(set) = receive_sets.get(site.module.as_str()) else {
                continue; // not a known actor module — a different check's job.
            };
            if set.contains(site.message.as_str()) {
                continue;
            }
            let span = Span::new(
                f.file,
                BytePos::new(u32::try_from(site.payload.0).unwrap_or(u32::MAX)),
                BytePos::new(u32::try_from(site.payload.1).unwrap_or(u32::MAX)),
            );
            let mut diag = Diagnostic::error(
                "E0736",
                format!(
                    "actor `{}` declares no `receive` accepting `{}::{}`",
                    site.module, site.module, site.message
                ),
                span,
            );
            if let Some(&decl_span) = declared_at.get(site.module.as_str()) {
                diag = diag.with_label(
                    decl_span,
                    format!(
                        "actor `{}` declared here — none of its `receive<T>` slots accepts \
                         this message",
                        site.module
                    ),
                );
            }
            out.push(diag);
        }
    }
    out
}
