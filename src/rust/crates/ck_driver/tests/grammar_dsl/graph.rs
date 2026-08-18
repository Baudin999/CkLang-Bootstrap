//! **The grammar as a GRAPH** — reachability, recursive components, and the
//! declared entry points that are not reachable by a `Ref`.
//!
//! This is MECHANISM: reading `Grammar.ckx` into (productions, shapes, edges),
//! walking the closure out of the start symbol, and finding the strongly
//! connected components the depth arithmetic needs. Two test binaries consume
//! it — `grammar_structure.rs` (the structural gates) and `grammar_stage1.rs`
//! (the bound gates) — so it lives here rather than in either.
//!
//! [`UNREACHABLE_BY_DESIGN`] is the one POLICY list that lives beside the
//! mechanism, and deliberately: it is the definition of the ACCOUNTED closure,
//! which both binaries compute over. Splitting it would mean two copies of a
//! list whose whole purpose is to be the single answer to "what may sit outside
//! the start symbol's reach".

use std::collections::{BTreeMap, BTreeSet};

use super::scan::{Shape, scan};
use super::{Production, productions, stdlib_unit, token_class_spellings};

/// The Stage-5 productions `Grammar.ckx` forward-references (`plan_grammar.md`
/// §6 — "the expression grammar joins `Grammar.ckx`"). They are the ONLY names
/// a production may reference without declaring, and naming them is what makes
/// every *other* dangling reference a harness failure.
///
/// `pattern` joins `expr` because a pattern is the binder side of an expression
/// — `ConsPattern ::= PathExpr …` is built on a path expression and a literal
/// pattern is `LiteralDSL`'s rung — so the two arrive in the same stage or not
/// at all.
pub const STAGE_5_FORWARD_REFS: &[&str] = &["expr", "pattern"];

/// Productions the start symbol cannot reach, and the reason each is
/// legitimate. Anything NOT here must be reachable from `source_file`
/// (`every_production_is_reachable_from_the_start_symbol`).
///
/// There are exactly two reasons a production may sit outside the closure, and
/// both are structural rather than "not done yet":
///
///   · **the EXPRESSION rung** — reachable only from `expr`, which is a
///     Stage-5 seam. Declaring these forms now is what gives their keywords and
///     glyphs an owner (`plan_grammar.md` §3.1); Stage 5 wires them in by
///     declaring `expr`, and every entry marked so leaves this list in that
///     commit with no other edit.
///   · **the PRATT rung** — infix and postfix TAILS. They are not context-free
///     productions at all: the expression grammar is a precedence-climbing
///     engine over `Operators.ck` rows (`plan_grammar.md` §3.2), so a tail is
///     entered by the engine after its left operand, never by a `Ref` from
///     above. Spelling them as tails is what keeps the CF grammar
///     LEFT-RECURSION-FREE, which §2e's regularity claim depends on.
pub const UNREACHABLE_BY_DESIGN: &[(&str, &str)] = &[
    (
        "literal",
        "EXPRESSION rung: every literal form, entered from `expr` (Stage 5). It \
         is what owns `true` / `false`, the one literal shape the `Literal<T>` \
         claim vocabulary does not reach.",
    ),
    (
        "list_lit",
        "EXPRESSION rung: entered from `expr` (Stage 5); owns `[` and `]`",
    ),
    (
        "tuple_lit",
        "EXPRESSION rung: entered from `expr` (Stage 5) — the LITERAL of the \
         three tuple forms, whose TYPE sibling `named_tuple_ty` is reachable",
    ),
    (
        "lambda_expr",
        "EXPRESSION rung: entered from `expr` (Stage 5); owns `=>`",
    ),
    (
        "member_tail",
        "PRATT rung: the `.` postfix tier, applied by the precedence engine to \
         a left operand — never reached by a Ref",
    ),
    (
        "range_tail",
        "PRATT rung: the `..`/`..=` sigil tier (`ck_parser/src/expr.rs:175-182`)",
    ),
    (
        "type_test_tail",
        "PRATT rung: the `is` word-operator tier, the TYPE algebra in value \
         position; owns `not`",
    ),
    (
        "with_tail",
        "PRATT rung: the one mutation operator, `with` / `with mut`",
    ),
    (
        "turbofish",
        "PRATT rung: THE universal explicit pin, a POSTFIX form — every corpus \
         use attaches it to an already-parsed path or literal \
         (`Floor::load::<Int>`, `[]::<ClientId, 100>`)",
    ),
    (
        "coercion_tail",
        "PRATT rung: the turbofish's letter-led sibling, `value::Name<…>` — a \
         POSTFIX form applied to an already-parsed receiver, and the only one \
         whose FOLLOW set the parser must test (`ck_parser/src/path.rs`, \
         `at_terminal_coercion_target_with_args`)",
    ),
];

/// `Grammar.ckx` as a graph: the declarations, each one's scanned [`Shape`],
/// and the reference edges between them.
pub struct Grammar {
    pub src: String,
    pub prods: Vec<Production>,
    pub classes: BTreeSet<String>,
    pub shapes: BTreeMap<String, Shape>,
    pub refs: BTreeMap<String, BTreeSet<String>>,
    pub sources: BTreeMap<String, String>,
}

pub fn grammar() -> Grammar {
    let src = stdlib_unit("Grammar.ckx");
    let prods = productions(&src);
    assert!(
        !prods.is_empty(),
        "no `const … : Production<N> = `…`` declarations found in Grammar.ckx"
    );
    let classes = token_class_spellings(&src);
    let mut errors = Vec::new();
    let mut shapes = BTreeMap::new();
    let mut refs = BTreeMap::new();
    let mut sources = BTreeMap::new();
    for p in &prods {
        let shape = scan(&p.source, &classes, &mut errors);
        refs.insert(p.name.clone(), shape.refs.clone());
        shapes.insert(p.name.clone(), shape);
        sources.insert(p.name.clone(), p.source.clone());
    }
    assert!(errors.is_empty(), "Grammar.ckx did not scan: {errors:?}");
    Grammar {
        src,
        prods,
        classes,
        shapes,
        refs,
        sources,
    }
}

impl Grammar {
    /// The transitive closure of `Ref` edges out of `source_file` — the
    /// productions an instance of the language can actually use.
    pub fn reachable(&self) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut stack = vec!["source_file".to_owned()];
        while let Some(name) = stack.pop() {
            if STAGE_5_FORWARD_REFS.contains(&name.as_str()) || !seen.insert(name.clone()) {
                continue;
            }
            for r in self.refs.get(&name).into_iter().flatten() {
                stack.push(r.clone());
            }
        }
        seen
    }

    /// The productions whose vocabulary the language ACCOUNTS FOR: the
    /// reachable closure plus the allow-listed rungs, each of which is entered
    /// by a mechanism other than a `Ref` from the start symbol.
    pub fn accounted(&self) -> BTreeSet<String> {
        let mut out = self.reachable();
        for (name, _) in UNREACHABLE_BY_DESIGN {
            out.insert((*name).to_owned());
            // A rung's own references are accounted for with it — `list_lit`
            // owning `[` accounts for whatever `list_lit` reaches.
            let mut stack = vec![(*name).to_owned()];
            while let Some(n) = stack.pop() {
                for r in self.refs.get(&n).into_iter().flatten() {
                    if !STAGE_5_FORWARD_REFS.contains(&r.as_str()) && out.insert(r.clone()) {
                        stack.push(r.clone());
                    }
                }
            }
        }
        out
    }

    /// The strongly-connected components of the reference graph, keyed by
    /// member name — the RECURSIVE COMPONENTS. Bounds compose along the
    /// condensation's edges; inside a component there is no ordering to compose
    /// along, so the whole component shares one declared depth.
    pub fn components(&self) -> BTreeMap<String, usize> {
        let mut state = Tarjan {
            g: self,
            index: BTreeMap::new(),
            low: BTreeMap::new(),
            on_stack: BTreeSet::new(),
            stack: Vec::new(),
            next: 0,
            comp: BTreeMap::new(),
            comps: 0,
        };
        for name in self.shapes.keys() {
            if !state.index.contains_key(name) {
                state.walk(name);
            }
        }
        state.comp
    }
}

/// Tarjan's SCC walk over the `Ref` graph.
struct Tarjan<'a> {
    g: &'a Grammar,
    index: BTreeMap<String, usize>,
    low: BTreeMap<String, usize>,
    on_stack: BTreeSet<String>,
    stack: Vec<String>,
    next: usize,
    comp: BTreeMap<String, usize>,
    comps: usize,
}

impl Tarjan<'_> {
    fn walk(&mut self, name: &str) {
        self.index.insert(name.to_owned(), self.next);
        self.low.insert(name.to_owned(), self.next);
        self.next += 1;
        self.stack.push(name.to_owned());
        self.on_stack.insert(name.to_owned());
        for r in self.g.refs.get(name).into_iter().flatten() {
            if !self.g.shapes.contains_key(r) {
                continue;
            }
            if !self.index.contains_key(r) {
                self.walk(r);
                let low = self.low[r];
                let here = self.low[name];
                self.low.insert(name.to_owned(), here.min(low));
            } else if self.on_stack.contains(r) {
                let seen = self.index[r];
                let here = self.low[name];
                self.low.insert(name.to_owned(), here.min(seen));
            }
        }
        if self.low[name] == self.index[name] {
            while let Some(member) = self.stack.pop() {
                self.on_stack.remove(&member);
                let done = member == name;
                self.comp.insert(member, self.comps);
                if done {
                    break;
                }
            }
            self.comps += 1;
        }
    }
}
