// Parser — the implementation: `parse` and its private recursive-descent
// helpers. `RouteErr` is declared in `Parser.ckh` and used by name; everything
// below that is not in the header is private to the module (docs/modules.md ·
// "Visibility is structural").
//
// The shape is a small recursive-descent parser over `List<Char>`:
//
//   parse          guards the leading "/", splits the rest into segments
//     walk         walks the segments, enforcing greedy-modifier-is-last (E0702)
//       classify   one segment -> Literal | Placeholder | wildcard sugar | error
//         parse_placeholder / strip_braces / parse_inner / finish_placeholder
//                  the `{name (: Type)? (?|*|+)?}` interior
//
// Errors are RETURNED, not raised: every fallible step returns `... or RouteErr`
// and the caller matches it. There is no `effect Panic` and no `catch` anywhere
// (docs/errors.md) — a malformed pattern is an accountable outcome, not a crash.
//
// Two PROVISIONAL string primitives carry the lexing (see Parser.ckh · "Pending
// string surface"): `String.chars()` to view a pattern as characters, and
// `String::from_chars(...)` to rebuild the name / literal / type-name strings.
// Both are flagged at their use sites. Everything else is locked language: list
// patterns (docs/syntax.md · "List patterns"), `match` with literal element
// patterns (docs/types.md · "Pattern matching"), `==` value comparison
// (docs/assert.md · value-level operators), and `+` over the String/EmptyString
// split (docs/stdlib/type_strings.md). Every construct is traceable to the docs.

mod Parser

// --- Entry point ----------------------------------------------------------
//
// `pattern: String` is non-empty by type (type_strings.md), so the empty pattern
// is already excluded at the call site. `pattern.chars()` is the first
// PROVISIONAL primitive (String -> List<Char>). The root route `"/"` is the
// empty segment list; a leading `"/"` plus more is split on `'/'` and walked;
// anything not starting with `'/'` is malformed.
fn parse(pattern: String) -> Route::Route or RouteErr {
  match pattern.chars() {
    ['/']          -> Route::Route { segments: [] },
    ['/', ..rest]  -> match walk(split_on(rest, '/')) {
                        e:    RouteErr             -> e
                        segs: List<Route::Segment> -> Route::Route { segments: segs }
                      },
    cs: List<Char> -> RouteErr::Malformed(("a route must begin with '/': '" ++ pattern) ++ "'")
  }
}

// --- Segment walk + greedy-is-last rule -----------------------------------
//
// Recurses the segment list. The `[seg, ..rest]` arm sees a segment that is NOT
// the last (the tail is non-empty), so a greedy modifier there is E0702
// (docs/http-routing.md · "Modifiers": greedy modifiers "may only appear in the
// last segment"). The `[seg]` arm is the final segment, where greedy is allowed.
// The empty arm is only for exhaustiveness — `parse` never calls `walk` with an
// empty list (splitting a non-empty remainder yields at least one segment).
fn walk(raw: List<List<Char>>) -> List<Route::Segment> or RouteErr {
  match raw {
    []            -> [],
    [seg]         -> match classify(seg) {
                       e: RouteErr       -> e
                       s: Route::Segment -> [s]
                     },
    [seg, ..rest] -> match classify(seg) {
                       e: RouteErr       -> e
                       s: Route::Segment -> match is_greedy(s) {
                         true  -> RouteErr::GreedyNotLast("a greedy modifier ('+' or '*') may appear only in the final segment")
                         false -> match walk(rest) {
                           e:    RouteErr             -> e
                           more: List<Route::Segment> -> [s] ++ more
                         }
                       }
                     }
  }
}

// A placeholder is greedy when its modifier consumes the path remainder.
// Destructures named-field variants by field pun (docs/types.md).
fn is_greedy(s: Route::Segment) -> Bool {
  match s {
    Route::Segment::Literal { .. }               -> false
    Route::Segment::Placeholder { modifier, .. } -> match modifier {
      Route::Modifier::OneOrMore  -> true
      Route::Modifier::ZeroOrMore -> true
      Route::Modifier::One        -> false
      Route::Modifier::Optional   -> false
    }
  }
}

// --- Classifying one segment ----------------------------------------------
//
// `*` and `**` are the anonymous wildcards — sugar for `{_: String}` and
// `{_: String+}` (docs/http-routing.md · grammar table), so they build the same
// `Placeholder` AST with name `"_"`. An empty segment means `//` or a trailing
// `/`. A `{`-prefixed segment is a placeholder; everything else is a literal.
fn classify(seg: List<Char>) -> Route::Segment or RouteErr {
  match seg {
    []             -> RouteErr::Malformed("empty path segment — a route may not contain '//' or a trailing '/'"),
    ['*']          -> Route::Segment::Placeholder { name: "_", ty: Route::TypeRef::String, modifier: Route::Modifier::One },
    ['*', '*']     -> Route::Segment::Placeholder { name: "_", ty: Route::TypeRef::String, modifier: Route::Modifier::OneOrMore },
    ['{', ..]      -> parse_placeholder(seg),
    cs: List<Char> -> classify_literal(cs)
  }
}

// A literal segment may not contain a structural brace (docs/http-routing.md ·
// "Literal braces and escapes": `{`/`}` are reserved, no source-level literal
// braces). The `from_chars` here is PROVISIONAL (List<Char> -> String). The
// `EmptyString` arm is unreachable — `classify` already handled the empty
// segment — but the String/EmptyString match is exhaustive and documents that a
// literal's value is a non-empty `String`.
fn classify_literal(cs: List<Char>) -> Route::Segment or RouteErr {
  match has_brace(cs) {
    true  -> RouteErr::Malformed(("a literal segment may not contain '{' or '}': '" ++ hint_text(cs)) ++ "'")
    false -> match String::from_chars(cs) {
               EmptyString -> RouteErr::Malformed("empty literal segment")
               s: String   -> Route::Segment::Literal { value: s }
             }
  }
}

// --- Placeholder interior -------------------------------------------------
//
// `strip_braces` removes the wrapping `{` `}` and verifies the closing brace is
// present; `parse_inner` then peels an optional trailing modifier; and
// `finish_placeholder` splits the remainder into name and optional type.
fn parse_placeholder(seg: List<Char>) -> Route::Segment or RouteErr {
  match strip_braces(seg) {
    e:     RouteErr   -> e
    inner: List<Char> -> parse_inner(inner)
  }
}

// `seg` is `{`-prefixed (guaranteed by `classify`). Require a trailing `}`; the
// interior may be empty here — `build_placeholder` rejects the empty name. The
// literal-tail pattern `[..inner, '}']` combines a list spread with a literal
// element (docs/syntax.md · `[..init, y]`; docs/types.md · literal patterns).
fn strip_braces(seg: List<Char>) -> List<Char> or RouteErr {
  match seg {
    ['{', ..after] -> match after {
                        [..inner, '}'] -> inner,
                        cs: List<Char> -> RouteErr::Malformed(("placeholder is missing its closing '}': '{" ++ hint_text(cs)) ++ "'")
                      },
    cs: List<Char> -> RouteErr::Malformed(("internal: strip_braces expected a '{'-prefixed segment, got '" ++ hint_text(cs)) ++ "'")
  }
}

// Peel one trailing modifier sigil if present; otherwise the modifier is `One`.
// The literal-tail arms test the last character; a segment with no sigil falls
// to the catch-all. An empty interior (`{}`) flows through with `One` and is
// rejected downstream as an empty name.
fn parse_inner(inner: List<Char>) -> Route::Segment or RouteErr {
  match inner {
    [..core, '?'] -> finish_placeholder(core, Route::Modifier::Optional),
    [..core, '*'] -> finish_placeholder(core, Route::Modifier::ZeroOrMore),
    [..core, '+'] -> finish_placeholder(core, Route::Modifier::OneOrMore),
    cs: List<Char> -> finish_placeholder(cs, Route::Modifier::One)
  }
}

// Split the name from the optional `: type`. No `:` means the type defaults to
// `String` (docs/http-routing.md · grammar table). More than one `:` is
// malformed.
fn finish_placeholder(core: List<Char>, modifier: Route::Modifier) -> Route::Segment or RouteErr {
  match split_on(core, ':') {
    [name_cs]          -> build_placeholder(name_cs, Route::TypeRef::String, modifier),
    [name_cs, type_cs] -> match resolve_type(type_cs) {
                            e:  RouteErr        -> e
                            ty: Route::TypeRef  -> build_placeholder(name_cs, ty, modifier)
                          },
    other: List<List<Char>> -> RouteErr::Malformed("a placeholder may contain at most one ':' (name : type)")
  }
}

// Build the `Placeholder`, trimming spaces around the name. The PROVISIONAL
// `from_chars` returns `String or EmptyString`, and matching on that is exactly
// what enforces the non-empty-name rule: the `EmptyString` arm is the only place
// an empty name can be caught, and it returns `Malformed` rather than silently
// producing a placeholder with no name.
fn build_placeholder(name_cs: List<Char>, ty: Route::TypeRef, modifier: Route::Modifier) -> Route::Segment or RouteErr {
  match String::from_chars(trim_spaces(name_cs)) {
    EmptyString  -> RouteErr::Malformed("a placeholder must have a non-empty name ('{}' or '{: Int}' is invalid)")
    name: String -> Route::Segment::Placeholder { name: name, ty: ty, modifier: modifier }
  }
}

// Resolve a placeholder's type name against the built-in set (Route::TypeRef).
// String-literal match arms (`"Int" -> ...`) classify the trimmed name; the
// `name: String` arm catches every other non-empty name as an unknown type
// (E0703), reporting it back as the `UnknownType` payload. Matching the literal
// strings is the same pattern family as todo/'s integer-literal arms
// (`SqlValue::Int(0)`); see docs/types.md · "Pattern matching".
fn resolve_type(type_cs: List<Char>) -> Route::TypeRef or RouteErr {
  match String::from_chars(trim_spaces(type_cs)) {
    EmptyString  -> RouteErr::Malformed("the type after ':' in a placeholder is empty")
    "String"     -> Route::TypeRef::String
    "Int"        -> Route::TypeRef::Int
    "Bool"       -> Route::TypeRef::Bool
    "UUID"       -> Route::TypeRef::UUID
    name: String -> RouteErr::UnknownType(name, ("unknown placeholder type '" ++ name) ++ "'; the built-in path types are String, Int, Bool, UUID")
  }
}

// --- Character-list helpers (private) -------------------------------------
//
// Split a `List<Char>` on a separator, keeping empty pieces (so a leading,
// trailing, or doubled separator yields an empty segment the classifier rejects).
// Uses `let mut` accumulators and a `for` over the list. There is no bare `=`
// reassignment in CkLang, by design (docs/actors.md), so the accumulators grow
// and empty in place through the list ops — `.append` / `.clear`, as
// corpus/mock_mutate's mock does. `c == sep` is value-level Char equality
// (docs/assert.md · value-level operators).
fn split_on(cs: List<Char>, sep: Char) -> List<List<Char>> {
  let mut out: List<List<Char>> = [];
  let mut cur: List<Char>       = [];
  for c in cs {
    match c == sep {
      true  -> { out.append(cur); cur.clear(); }
      false -> { cur.append(c); }
    }
  }
  out ++ [cur]
}

// True if any character is a structural brace.
fn has_brace(cs: List<Char>) -> Bool {
  match cs {
    []          -> false,
    ['{', ..]   -> true,
    ['}', ..]   -> true,
    [_, ..rest] -> has_brace(rest)
  }
}

// Trim leading and trailing ASCII spaces. (Full whitespace / identifier
// validation needs Char categorization — `is_letter` / `is_digit` — which is
// pending design, docs/stdlib/type_primitives.md · "Char operations"; this
// handles the one whitespace form the grammar examples use: the space after `:`
// in `{id: Int}`.)
fn trim_spaces(cs: List<Char>) -> List<Char> {
  drop_trailing_space(drop_leading_space(cs))
}

fn drop_leading_space(cs: List<Char>) -> List<Char> {
  match cs {
    [' ', ..rest]     -> drop_leading_space(rest),
    other: List<Char> -> other
  }
}

fn drop_trailing_space(cs: List<Char>) -> List<Char> {
  match cs {
    [..init, ' ']     -> drop_trailing_space(init),
    other: List<Char> -> other
  }
}

// Render a `List<Char>` for an error hint; the hint must be a non-empty `String`
// (docs/stdlib/type_strings.md · "Where the non-empty String matters most"), so
// the empty case becomes the literal `(empty)`. Uses the PROVISIONAL `from_chars`.
fn hint_text(cs: List<Char>) -> String {
  match String::from_chars(cs) {
    EmptyString -> "(empty)"
    s: String   -> s
  }
}
