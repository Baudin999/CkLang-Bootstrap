// Main — the route-parser app: the entry actor that runs the parser, and the
// tests that pin its behaviour.
//
// Like greeter/, this app *consumes* a stdlib effect (`Log`) and names no
// provider — the sibling `config.dev.ck` binds `Log <- StdoutLog` for the run
// path. Unlike greeter/, the work it logs comes from two regular modules of its
// own (`Route`, `Parser`); cross-module references are fully qualified, there
// are no imports (docs/modules.md · "Imports — none"). The runtime starts the
// project at `actor Main` in `Main.ck` (docs/modules.md · "Entry point"), so the
// entry actor lives here.
//
// FAILURE MODEL (docs/errors.md): `Parser::parse` RETURNS `Route::Route or
// Parser::RouteErr`. Nothing raises, so `spawn` carries no `effect Panic` and
// there is no `catch`; the parse outcome is handled by matching. Every construct
// is traceable to the design docs; this file invents nothing.

mod Main

// --- Entry actor ----------------------------------------------------------
//
// Parse a handful of patterns and log each outcome: a success logs the
// round-tripped canonical form (proof the AST is faithful), a failure logs the
// error's `hint`. `spawn` declares only `effect Log` — `Parser::parse` and
// `Route::show_route` are pure (their allocation marker `Alloc<Ctx>` is attached
// by the compiler, never spelled — docs/stdlib/effect_alloc.md). The third
// pattern is deliberately malformed (a greedy `**` before a later segment) to
// show the returned-error arm firing.
actor Main {
  fn spawn() -> Unit effect Log {
    let patterns = [
      "/api/users/{id: Int}/files/{path: String+}",
      "/api/users/me",
      "/api/files/**/{name}",
    ];
    for p in patterns {
      match Parser::parse(p) {
        r: Route::Route     -> Log::info((("ok   " ++ p) ++ "  ->  ") ++ Route::show_route(r))
        e: Parser::RouteErr -> Log::error((("bad  " ++ p) ++ "  ->  ") ++ e.hint)
      }
    }
  }

  // Every actor carries a `test {}` block (docs/actors.md · "test"). `Main` has
  // no state and nothing consumes its mock, so it is empty; the compiler infers
  // an empty `spawn`. What `Main` verifies lives in the `test fn`s below.
  test {}
}

// --- Tests: pure, no effects, no mocks ------------------------------------
//
// The parser is a pure function, so its tests construct inputs directly and
// match the returned `Route::Route or Parser::RouteErr` — no effect resolves, no
// mock is named (contrast todo/, where a test names `(store: TaskStore)` to get a
// mock handle). Tests assert; they never raise (docs/compiler-level-testing.md).
// Every type `composes Equals`, so a whole AST can be asserted in one
// `Assert::equal` against the expected `Route` (docs/records.md · auto-derived
// equality).

// A typical route: two literals and a typed placeholder. The default-`String`
// and `One`-modifier defaults are exercised by the literals/placeholder shape.
test fn parses_literals_and_a_typed_placeholder() effect Assert {
  match Parser::parse("/api/users/{id: Int}") {
    r: Route::Route -> Assert::equal(
      r,
      Route::Route { segments: [
        Route::Segment::Literal { value: "api" },
        Route::Segment::Literal { value: "users" },
        Route::Segment::Placeholder { name: "id", ty: Route::TypeRef::Int, modifier: Route::Modifier::One },
      ] },
      "parses two literals and a typed Int placeholder"
    )
    e: Parser::RouteErr -> Assert::check(false, "should parse: " ++ e.hint)
  }
}

// A `{name}` with no `: Type` defaults to `String`; `?` makes it optional.
test fn defaults_to_string_and_reads_the_optional_modifier() effect Assert {
  match Parser::parse("/users/{id?}") {
    r: Route::Route -> Assert::equal(
      r,
      Route::Route { segments: [
        Route::Segment::Literal { value: "users" },
        Route::Segment::Placeholder { name: "id", ty: Route::TypeRef::String, modifier: Route::Modifier::Optional },
      ] },
      "an untyped placeholder defaults to String; '?' is the Optional modifier"
    )
    e: Parser::RouteErr -> Assert::check(false, "should parse: " ++ e.hint)
  }
}

// `**` desugars to an anonymous one-or-more placeholder named `_`
// (docs/http-routing.md · grammar table).
test fn desugars_double_wildcard_to_anonymous_placeholder() effect Assert {
  match Parser::parse("/files/**") {
    r: Route::Route -> Assert::equal(
      r,
      Route::Route { segments: [
        Route::Segment::Literal { value: "files" },
        Route::Segment::Placeholder { name: "_", ty: Route::TypeRef::String, modifier: Route::Modifier::OneOrMore },
      ] },
      "'**' desugars to {_: String+}"
    )
    e: Parser::RouteErr -> Assert::check(false, "should parse: " ++ e.hint)
  }
}

// `show_route` is the inverse of `parse` on *canonical* input: parsing then
// rendering yields the same string. "Canonical" means the default `String` type
// is written implicitly — `{path+}`, not `{path: String+}` — since `show_route`
// omits the default (Route.ck · show_type). The explicit-`String` form parses to
// the identical AST but renders back in this shorter canonical form, which is
// exactly what makes show_route a canonicalizer.
test fn show_route_round_trips_canonical_input() effect Assert {
  match Parser::parse("/api/users/{id: Int}/files/{path+}") {
    r: Route::Route -> Assert::equal(
      Route::show_route(r),
      "/api/users/{id: Int}/files/{path+}",
      "show_route renders the parsed AST back to its canonical pattern"
    )
    e: Parser::RouteErr -> Assert::check(false, "should parse: " ++ e.hint)
  }
}

// And the non-canonical form proves the point: an explicit `: String` parses to
// the same AST and therefore canonicalizes to the shorter form.
test fn show_route_canonicalizes_the_explicit_string_type() effect Assert {
  match Parser::parse("/files/{path: String+}") {
    r: Route::Route -> Assert::equal(
      Route::show_route(r),
      "/files/{path+}",
      "an explicit ': String' is the default, so it renders implicitly"
    )
    e: Parser::RouteErr -> Assert::check(false, "should parse: " ++ e.hint)
  }
}

// An unknown placeholder type RETURNS `UnknownType` (E0703), reporting the
// offending name back as the payload — matched here, not echoed from the hint.
test fn rejects_an_unknown_placeholder_type() effect Assert {
  match Parser::parse("/users/{id: Bogus}") {
    r: Route::Route                     -> Assert::check(false, "an unknown type should be rejected")
    Parser::RouteErr::UnknownType(name) -> Assert::equal(name, "Bogus", "the unknown type name is reported back")
    Parser::RouteErr::Malformed         -> Assert::check(false, "expected UnknownType, not Malformed")
    Parser::RouteErr::GreedyNotLast     -> Assert::check(false, "expected UnknownType, not GreedyNotLast")
  }
}

// A greedy modifier before the final segment RETURNS `GreedyNotLast` (E0702).
test fn rejects_a_greedy_modifier_before_the_final_segment() effect Assert {
  match Parser::parse("/files/{path: String+}/extra") {
    r: Route::Route                  -> Assert::check(false, "greedy-before-last should be rejected")
    Parser::RouteErr::GreedyNotLast  -> { }
    Parser::RouteErr::Malformed      -> Assert::check(false, "expected GreedyNotLast, not Malformed")
    Parser::RouteErr::UnknownType(_) -> Assert::check(false, "expected GreedyNotLast, not UnknownType")
  }
}

// An empty placeholder name RETURNS `Malformed` (E0701).
test fn rejects_an_empty_placeholder_name() effect Assert {
  match Parser::parse("/users/{}") {
    r: Route::Route                  -> Assert::check(false, "'{}' has no name and should be rejected")
    Parser::RouteErr::Malformed      -> { }
    Parser::RouteErr::GreedyNotLast  -> Assert::check(false, "expected Malformed, not GreedyNotLast")
    Parser::RouteErr::UnknownType(_) -> Assert::check(false, "expected Malformed, not UnknownType")
  }
}

// A pattern that does not begin with '/' RETURNS `Malformed` (E0701).
test fn rejects_a_pattern_without_a_leading_slash() effect Assert {
  match Parser::parse("api/users") {
    r: Route::Route                  -> Assert::check(false, "a route must begin with '/'")
    Parser::RouteErr::Malformed      -> { }
    Parser::RouteErr::GreedyNotLast  -> Assert::check(false, "expected Malformed, not GreedyNotLast")
    Parser::RouteErr::UnknownType(_) -> Assert::check(false, "expected Malformed, not UnknownType")
  }
}
