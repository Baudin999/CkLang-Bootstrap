// variants — the P2.3 gating fixture: bare-variant `data` types (construction +
// equality + as a record field), executed end-to-end under `ckc test`.
//
// `data` is SUGAR over records + or-unions, and variants stay NAMESPACED
// (`Color::Red`). A BARE variant (no payload) takes the max of its cases, which
// — with every case empty — is just a small integer TAG (its 0-based declaration
// index: Red = 0, Green = 1, Blue = 2), one word, no header, no GC
// (docs/impl/memory-model/arenas.md). So a variant value IS its tag:
//
//   - construction `Color::Red` lowers to that tag constant;
//   - equality `==` between two `Color`s is an integer compare of tags (value
//     `==`, not the type-algebra `is`); `Assert::equal(a, b, hint)` desugars to
//     `check(a == b, hint)`, a NON-FATAL meta observation (P2.1);
//   - a variant record field (`Marker { color: Color, n: Int }`) embeds the one
//     tag word, so the trailing `Int` still reads back past it.
//
// `actor Main` is the corpus convention (every app has a Main); `ckc test` runs
// the `test fn`s, not the actor.

mod Main

actor Main {
  fn spawn() {}
  test {}
}

data Color { Red, Green, Blue }

// A record whose first field is a bare variant (one tag word) and whose second
// is an `Int` — proving a variant embeds in the static frame layout and shifts
// the field after it by exactly one word.
record Marker {
  color: Color,
  n:     Int,
}

// Same variant compares equal to itself; distinct declaration indices are not
// asserted equal (they aren't). `;` terminates every statement (docs/syntax.md).
test fn variants_compare_by_tag() effect Assert {
  Assert::equal(Color::Red, Color::Red, "red equals red");
  Assert::equal(Color::Blue, Color::Blue, "blue equals blue");
}

// A variant as a record field: the projected field reads back the right variant,
// and the trailing `Int` reads back at the offset the one-word tag pushed it to.
test fn variant_field_projects_and_shifts() effect Assert {
  Assert::equal(Marker { color: Color::Green, n: 7 }.color, Color::Green, "field projects back to Green");
  Assert::equal(Marker { color: Color::Green, n: 7 }.n, 7, "Int after a variant field is 7");
}
