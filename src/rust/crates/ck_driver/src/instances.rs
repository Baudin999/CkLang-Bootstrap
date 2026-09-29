//! Which DECLARED instance a stateful actor provider's operations resolve to
//! (owner rulings #31 / #38, 2026-08-13) — the join between the `instances` roster's
//! roster and the §2a desugar's `actor … provides …` rows.
//!
//! > An effect bound to an actor provider with zero or more-than-one declared
//! > instance is a refusal in the E0504/E0505 family. — ruling #31
//!
//! The roster names actors by PATH (`Counter::Counter`) and the provider table
//! names providers by MODULE (`Counter`), so something has to hold both halves.
//! It is here rather than at either end because the third fact — whether the
//! actor REGISTERS when it starts — comes from a third place again (the
//! desugar's receive-set analysis, carried on `ck_load::LoadedFile`), and only
//! a registered start consumes a roster id.
//!
//! There is exactly one derivation of "what does the roster say about this
//! provider", and both consumers read it: the call-site refusal
//! (`crate::dispatch`) and the instance-id const seat the forwarders carry
//! (`crate::compile::seat_resolve`).

use std::collections::HashSet;

use ck_load::{InstanceBinding, LoadedProject};

/// One `actor … provides …` head, joined to what `instances` declares for it.
pub(crate) struct InstanceRow {
    /// The page's `mod Name` — the PROVIDER, as the provider table names it.
    pub(crate) module: String,
    /// The desugared record's name — the ACTOR.
    pub(crate) actor: String,
    /// The roster path (`module::actor`) — how `instances` names it, and the
    /// text a refusal hands the author to write.
    pub(crate) path: String,
    /// What the roster says.
    pub(crate) binding: InstanceBinding,
}

/// Every provider actor in the closure, with its roster verdict.
pub(crate) struct ProviderInstances {
    rows: Vec<InstanceRow>,
    /// Whether this closure's boot PLACES a root Supervisor (owner ruling #47).
    /// A declared instance's field address is only half of "can this call reach
    /// it": the liveness probe reads the registry, and the registry IS the
    /// root's own placed region. No placed root, no cell — and nothing left to
    /// fall back on now that the forwarder takes no caller context, which is
    /// what **E0508** refuses.
    rooted: bool,
}

impl ProviderInstances {
    /// Join the closure's provider actors against its roster.
    #[must_use]
    pub(crate) fn build(loaded: &LoadedProject) -> Self {
        // Which actor paths REGISTER when they start — every page's answer,
        // because a transient start anywhere in the roster shifts the ids of
        // every start after it (`Roster::instance_ids`).
        let registered: HashSet<String> = loaded
            .module_files()
            .filter_map(|f| {
                f.module_name()
                    .map(|m| (m.to_owned(), &f.registered_actors))
            })
            .flat_map(|(m, actors)| actors.iter().map(move |a| format!("{m}::{a}")))
            .collect();
        let mut rows = Vec::new();
        for f in loaded.module_files() {
            let Some(module) = f.module_name() else {
                continue;
            };
            for p in &f.actor_provides {
                let path = format!("{module}::{}", p.actor);
                let binding = loaded
                    .roster
                    .instance_binding(&path, |a| registered.contains(a));
                rows.push(InstanceRow {
                    module: module.to_owned(),
                    actor: p.actor.clone(),
                    path,
                    binding,
                });
            }
        }
        Self {
            rows,
            rooted: loaded.files.iter().any(|f| f.root_start.is_some()),
        }
    }

    /// Whether this closure's boot places a root Supervisor — see
    /// [`rooted`](Self::rooted).
    #[must_use]
    pub(crate) const fn rooted(&self) -> bool {
        self.rooted
    }

    /// The row for the provider module `name`, if it is an actor provider.
    #[must_use]
    pub(crate) fn by_provider(&self, name: &str) -> Option<&InstanceRow> {
        self.rows.iter().find(|r| r.module == name)
    }

    /// The row for one page's actor — the seat side's lookup.
    #[must_use]
    pub(crate) fn by_actor(&self, module: &str, actor: &str) -> Option<&InstanceRow> {
        self.rows
            .iter()
            .find(|r| r.module == module && r.actor == actor)
    }
}
