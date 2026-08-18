//! The **`Equals` auto-derive** — `record R composes Equals` expands to an
//! ordinary `impl Equals<R>` with a field-by-field body, at load time.
//!
//! Same shape and same reasoning as the §2a actor desugar
//! ([`crate::desugar`]): the clause stays in the surface grammar, the expansion
//! happens at a semantic stage, and the pass rewrites the page
//! **source-to-source** and re-parses, so resolve / type-check / lowering /
//! codegen consume only ordinary CkLang. `plan_traits.md` §3 is the reason it
//! cannot be anything else — "Structural equality is `Equals::equals`, an impl
//! per type … there is no compiler-level `==`" — so a derive has to produce a
//! real, hand-writable body, never a codegen arm. What this pass emits is
//! exactly what an author would have typed:
//!
//! ```text
//! record Pt composes Equals { x: Int, y: Int }
//!
//! // becomes
//!
//! record Pt { x: Int, y: Int }
//!
//! impl Equals<Pt> {
//!   fn equals(a: Pt, b: Pt) -> Bool = a.x == b.x && a.y == b.y
//!   fn not_equals(a: Pt, b: Pt) -> Bool = !(a.x == b.x && a.y == b.y)
//! }
//! ```
//!
//! **The clause is consumed, not kept.** `Equals` is cut out of the `composes`
//! list because the expansion IS the impl the clause asked for: leaving both
//! would put two rows on the `(Equals, Pt)` coherence key and the pass would
//! diagnose itself as **E0709**. Every other composed trait keeps its exact
//! source text, generic arguments included — the cut is a byte range around the
//! one `Equals` token, never a re-render of the clause.
//!
//! **Why this pass computes derivability itself rather than trusting E0711.**
//! `ck_types`' field rule (**E0711**) already refuses a `composes Equals` whose
//! field does not satisfy `Equals`, and it consults the coherence table — where
//! a `data … composes Equals` holds a row that no `==` can actually reach (its
//! values type as the *variants*, so the call is E0728: see the `OPEN` cell
//! `data_sum_composes_equals_has_no_equals_method`). A record whose field is
//! such a `data` therefore PASSES E0711 and would still fail inside a generated
//! body — `tests/corpus/stdlib/Log.ckh`'s `record LogLine composes Equals {
//! level: LogLevel, … }` is exactly that record, and it is in every app's
//! closure. So the pass derives only where the equality it is about to write
//! genuinely resolves: a field type reaches a REAL `impl Equals<…>`, or is
//! itself a record this pass derives (the fixpoint below). Everything else is
//! left untouched, keeping today's behaviour — and today's E0711 — verbatim.

use std::collections::{HashMap, HashSet};

use ck_syntax::{DeclHead, SyntaxChild, SyntaxKind, SyntaxNode, TypeRef, child_nodes};

/// The trait this pass derives. `ck_types`' `DERIVABLE_TRAITS` also names
/// `Hash`, which no standard library in either repo declares; when a real
/// `trait Hash` lands, its derive is a sibling of this one, not a case inside
/// it (the body is a hash-combine, not a conjunction of `==`).
const EQUALS: &str = "Equals";

/// One `record … composes Equals` the scan found.
#[derive(Debug)]
struct Candidate {
    /// Index into the loader's file list — the page to rewrite.
    file: usize,
    /// The record's name, which is also its `impl Equals<…>` type argument.
    name: String,
    /// `(field name, field type head)` in source order. The head is the
    /// type's first identifier (`List` for `List<Pos, 256>`), which is what
    /// decides whether an `Equals` exists for it.
    fields: Vec<(String, String)>,
    /// The byte range to delete so the `composes` clause loses `Equals` and
    /// keeps every other trait verbatim.
    cut: (usize, usize),
}

/// One page's rewrite: the byte ranges to delete, and the text to append.
pub(crate) struct PageEdit {
    /// Index into the loader's file list.
    pub(crate) file: usize,
    /// `composes`-clause cuts, ascending. Applied back-to-front so an earlier
    /// range stays valid while a later one is removed.
    cuts: Vec<(usize, usize)>,
    /// The generated `impl` blocks, already rendered.
    text: String,
}

impl PageEdit {
    /// Apply this edit to `src`, returning the regenerated page.
    pub(crate) fn apply(&self, src: &str) -> String {
        let mut out = src.to_owned();
        for &(start, end) in self.cuts.iter().rev() {
            out.replace_range(start..end, "");
        }
        out.push_str(&self.text);
        out
    }
}

/// The project-global scan behind the derive: every `type` alias, every real
/// `impl Equals<…>`, and every `record … composes Equals` in the closure.
///
/// It is one value rather than four free functions because the fixpoint needs
/// all four facts at once: a record is derivable only against the aliases, the
/// explicit impls, and the other records.
pub(crate) struct EqualsDerive {
    /// `type Int = i64` → `Int` ⇒ `i64`. Field-type heads resolve through this
    /// before anything else looks at them.
    aliases: HashMap<String, String>,
    /// The type heads carrying a hand-written `impl Equals<H, …>` anywhere in
    /// the closure — `i64`, `String`, `Color`, … The derive's ground truth:
    /// these are the equalities that already have a body.
    explicit: HashSet<String>,
    /// Every `record … composes Equals` in the closure, page-ordered.
    candidates: Vec<Candidate>,
}

impl EqualsDerive {
    /// Scan the closure. `pages` is `(file index, source, tree)` per loaded
    /// file, in loader order.
    pub(crate) fn scan(pages: &[(usize, &str, &SyntaxNode)]) -> Self {
        let mut this = Self {
            aliases: HashMap::new(),
            explicit: HashSet::new(),
            candidates: Vec::new(),
        };
        for &(file, src, tree) in pages {
            for node in child_nodes(tree) {
                this.scan_decl(file, src, node);
            }
        }
        this
    }

    /// Fold one top-level declaration into the scan.
    fn scan_decl(&mut self, file: usize, src: &str, node: &SyntaxNode) {
        match DeclHead::from_node(node) {
            Some(DeclHead::TypeAlias(alias)) => {
                if let (Some(name), Some(target)) = (alias.name(), alias.target())
                    && let Some(head) = type_head(target, src)
                {
                    self.aliases
                        .insert(name.text(src).to_owned(), head.to_owned());
                }
            }
            Some(DeclHead::Impl(decl)) => {
                if decl.trait_name().is_some_and(|t| t.text(src) == EQUALS)
                    && let Some(subject) = decl.self_type_name()
                {
                    self.explicit.insert(subject.text(src).to_owned());
                }
            }
            Some(DeclHead::Record(record)) => {
                if let Some(candidate) = candidate_of(file, src, node, record) {
                    self.candidates.push(candidate);
                }
            }
            _ => {}
        }
    }

    /// Follow `head` through the alias chain to the name a real `impl` would
    /// be written against (`Int` → `i64`). The hop count is capped so a
    /// cyclic alias (already a front-end error) cannot spin here.
    fn resolved(&self, head: &str) -> String {
        let mut seen = head;
        for _ in 0..8 {
            match self.aliases.get(seen) {
                Some(next) if next != seen => seen = next,
                _ => break,
            }
        }
        seen.to_owned()
    }

    /// Whether one field type head has an `Equals` this pass can call —
    /// a hand-written impl, or a record already known derivable.
    fn field_has_equals(&self, head: &str, derivable: &HashSet<String>) -> bool {
        let resolved = self.resolved(head);
        self.explicit.contains(&resolved) || derivable.contains(&resolved)
    }

    /// The least fixpoint: the records whose every field is comparable.
    ///
    /// A record composing `Equals` that ALSO carries a hand-written
    /// `impl Equals<R>` is excluded — the clause and the impl are the same
    /// claim twice, which `ck_types` phase 2 reports as **E0709**, and this
    /// pass must not silence that by expanding over it.
    fn derivable(&self) -> HashSet<String> {
        let mut derivable: HashSet<String> = HashSet::new();
        loop {
            let mut grew = false;
            for candidate in &self.candidates {
                if derivable.contains(&candidate.name) || self.explicit.contains(&candidate.name) {
                    continue;
                }
                let ready = candidate
                    .fields
                    .iter()
                    .all(|(_, head)| self.field_has_equals(head, &derivable));
                if ready {
                    derivable.insert(candidate.name.clone());
                    grew = true;
                }
            }
            if !grew {
                return derivable;
            }
        }
    }

    /// The per-page edits — one entry per page that gains at least one derived
    /// impl. Pages with nothing to derive are absent, so the loader leaves them
    /// (and their `Arc<SyntaxNode>`) untouched.
    pub(crate) fn edits(&self) -> Vec<PageEdit> {
        let derivable = self.derivable();
        let mut by_page: HashMap<usize, PageEdit> = HashMap::new();
        for candidate in &self.candidates {
            if !derivable.contains(&candidate.name) {
                continue;
            }
            let edit = by_page.entry(candidate.file).or_insert_with(|| PageEdit {
                file: candidate.file,
                cuts: Vec::new(),
                text: String::new(),
            });
            edit.cuts.push(candidate.cut);
            edit.text.push_str(&render(candidate));
        }
        let mut edits: Vec<PageEdit> = by_page.into_values().collect();
        for edit in &mut edits {
            edit.cuts.sort_unstable();
        }
        edits.sort_unstable_by_key(|e| e.file);
        edits
    }
}

/// View one `RecordDecl` node as a derive candidate, or `None` when it does not
/// compose `Equals`.
///
/// A **generic** record is refused: `impl Equals<Box<T>>` needs a
/// type-parameterised impl head, which the coherence key does not carry (a row
/// is keyed by head `TypeId`s), so an expansion would claim one instantiation
/// for all of them. No record in either repo's corpus is both generic and
/// `composes Equals`.
fn candidate_of(
    file: usize,
    src: &str,
    node: &SyntaxNode,
    record: ck_syntax::RecordDecl<'_>,
) -> Option<Candidate> {
    if !record.generic_params().is_empty() {
        return None;
    }
    let name = record.name()?.text(src).to_owned();
    let cut = equals_cut(src, node)?;
    let mut fields = Vec::new();
    for field in record.fields() {
        let (Some(field_name), Some(head)) =
            (field.name(), field.ty().and_then(|t| type_head(t, src)))
        else {
            return None;
        };
        fields.push((field_name.text(src).to_owned(), head.to_owned()));
    }
    Some(Candidate {
        file,
        name,
        fields,
        cut,
    })
}

/// The byte range whose deletion removes `Equals` from `node`'s `composes`
/// clause and leaves every other composed trait — with its generic arguments —
/// byte-identical.
///
/// Three shapes, and the separator is what distinguishes them: the sole trait
/// takes the whole clause; a leading or middle trait takes itself and the comma
/// AFTER it; a trailing trait takes the comma BEFORE it.
fn equals_cut(src: &str, node: &SyntaxNode) -> Option<(usize, usize)> {
    let clause = child_nodes(node).find(|n| n.kind == SyntaxKind::ComposesClause)?;
    let names: Vec<(usize, usize)> = clause
        .children
        .iter()
        .filter_map(|child| match child {
            ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
                Some((t.span.start.to_usize(), t.span.end.to_usize()))
            }
            _ => None,
        })
        .collect();
    let position = names.iter().position(|&(s, e)| &src[s..e] == EQUALS)?;
    let (start, end) = names[position];
    if names.len() == 1 {
        return Some((clause.span.start.to_usize(), clause.span.end.to_usize()));
    }
    if position + 1 < names.len() {
        // Not the last: swallow forward through the following comma and the
        // whitespace after it, so the next trait keeps its own leading layout.
        let mut cursor = end;
        let bytes = src.as_bytes();
        while cursor < names[position + 1].0 && bytes[cursor] != b',' {
            cursor += 1;
        }
        cursor = (cursor + 1).min(names[position + 1].0);
        while cursor < names[position + 1].0 && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        return Some((start, cursor));
    }
    // The last of several: swallow backward through the preceding comma.
    let mut cursor = start;
    let bytes = src.as_bytes();
    while cursor > names[position - 1].1 && bytes[cursor - 1] != b',' {
        cursor -= 1;
    }
    cursor = cursor.saturating_sub(1).max(names[position - 1].1);
    Some((cursor, end))
}

/// The **head name** of a type reference — `List` in `List<Pos, 256>`, `i64`
/// in `i64` — as the first `Ident` of its subtree in pre-order.
///
/// A **union** (`Int or Error`) or a **tuple** yields `None`: neither has a
/// single head to hang an `Equals` on, and taking the first member's name would
/// silently derive a comparison over the wrong type. `ck_resolve` and
/// `ck_types` each keep their own single-head helper for their own stage's
/// rules (a qualified path and a generic head are `None` there); this one is
/// deliberately laxer on the generic head, because `String<8>`'s equality is
/// declared once, on the head, as `impl Equals<String<n>>`.
fn type_head<'a>(type_ref: TypeRef<'a>, src: &'a str) -> Option<&'a str> {
    if type_ref.is_union() || type_ref.is_tuple() {
        return None;
    }
    let mut work = vec![type_ref.node()];
    while let Some(node) = work.pop() {
        for child in &node.children {
            match child {
                SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
                    return Some(&src[t.span.start.to_usize()..t.span.end.to_usize()]);
                }
                SyntaxChild::Node(n) => work.insert(0, n),
                SyntaxChild::Token(_) => {}
            }
        }
    }
    None
}

/// Render one record's `impl Equals<R>` — the text an author would have
/// written. Field-by-field conjunction in declaration order; a record with no
/// fields is equal to itself by construction, so its body is the constant.
///
/// The conjunction is folded LEFT with explicit parentheses because CkLang has
/// no universal associativity: `a && b && c` is **E0146** ("same-precedence
/// operators do not chain without parentheses"), so a three-field record needs
/// `((a && b) && c)`. Two fields hide this — one `&&` chains with nothing — which
/// is exactly how it reached the corpus before `todo_effect`'s three-field
/// `Task` and `algorithms_Dijkstra_trapped`'s `Arc` caught it.
fn render(candidate: &Candidate) -> String {
    let name = &candidate.name;
    let mut conjuncts = candidate
        .fields
        .iter()
        .map(|(field, _)| format!("a.{field} == b.{field}"));
    let conjunction = match conjuncts.next() {
        None => "true".to_owned(),
        Some(first) => conjuncts.fold(first, |acc, next| format!("({acc} && {next})")),
    };
    format!(
        "\n\nimpl {EQUALS}<{name}> {{\n  \
         fn equals(a: {name}, b: {name}) -> Bool = {conjunction}\n  \
         fn not_equals(a: {name}, b: {name}) -> Bool = !({conjunction})\n}}\n"
    )
}

#[cfg(test)]
mod tests;
