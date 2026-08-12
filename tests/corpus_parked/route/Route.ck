// Route — the implementation file: the body of `show_route` plus its private
// rendering helpers. The type declarations are NOT repeated here; they live in
// `Route.ckh` and are used by name (docs/modules.md · "What goes where": a
// `data`/`record` declaration is header-only). Anything declared only in this
// file is private to the module (docs/modules.md · "Visibility is structural").
//
// Within `mod Route` the module's own types are in scope unqualified — `Route`,
// `Segment`, `TypeRef`, `Modifier` — the same way todo/Todo.ck writes `Task`
// rather than `Todo::Task` inside its own module. Other modules (Parser, Main)
// path to them as `Route::Route`, `Route::Segment`, and so on.
//
// Rendering is pure string assembly over fields that are already `String`s, so
// it leans on no pending string operations — only `+` concatenation across the
// `String` / `EmptyString` split (docs/stdlib/type_strings.md · "Operators
// across the split"). Every construct is traceable to the design docs.

mod Route

// `show_route` dispatches on the segment list: the empty route is the root
// `"/"`; otherwise a leading `"/"` followed by the segments joined by `"/"`.
// `join` returns `String or EmptyString` (it is `EmptyString` only for the empty
// list, which `show_route` never passes it), and `"/" + (String or EmptyString)`
// narrows to `String` (type_strings.md · the concat table). List patterns `[]` /
// `s: List<Segment>` are from docs/syntax.md · "List patterns".
fn show_route(r: Route) -> String {
  match r.segments {
    []                  -> "/"
    segs: List<Segment> -> "/" ++ join(segs)
  }
}

// Private (impl-only): join segment renderings with "/". Recursion over the
// list-pattern shapes `[]` / `[s]` / `[s, ..rest]` (docs/syntax.md). No `<raises>`
// or docstring — privates carry no public contract (docs/modules.md).
fn join(segs: List<Segment>) -> String or EmptyString {
  match segs {
    []          -> "",
    [s]         -> show_segment(s),
    [s, ..rest] -> (show_segment(s) ++ "/") ++ join(rest)
  }
}

// A literal renders as its text; a placeholder as `{name<type><modifier>}`,
// where the `: String` default type and the `One` (no-modifier) case render as
// nothing — the canonical, minimal form. Named-field variants destructure by
// field pun (`{ value }`, `{ name, ty, modifier }`) — docs/types.md · "Pattern
// matching".
fn show_segment(s: Segment) -> String {
  match s {
    Segment::Literal { value }                  -> value
    Segment::Placeholder { name, ty, modifier } -> ((("{" ++ name) ++ show_type(ty)) ++ show_modifier(modifier)) ++ "}"
  }
}

// The `: Type` suffix, omitting the `String` default so `{id}` round-trips as
// `{id}` rather than `{id: String}`.
fn show_type(ty: TypeRef) -> String or EmptyString {
  match ty {
    TypeRef::String -> ""
    TypeRef::Int    -> ": Int"
    TypeRef::Bool   -> ": Bool"
    TypeRef::UUID   -> ": UUID"
  }
}

// The trailing modifier sigil, empty for the `One` (exactly-one) default.
fn show_modifier(m: Modifier) -> String or EmptyString {
  match m {
    Modifier::One        -> ""
    Modifier::Optional   -> "?"
    Modifier::OneOrMore  -> "+"
    Modifier::ZeroOrMore -> "*"
  }
}
