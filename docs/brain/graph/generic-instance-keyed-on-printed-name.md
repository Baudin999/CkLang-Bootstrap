# generic-instance-keyed-on-printed-name

Confirmed: Option<Int> is not Option<i64>, and Option<String<5>> is not Option<List<byte,5>>, E0702; predates c1ec0aea

- Kind: finding
- Named-by: agent
- Born: 2026-10-07

## Edges
- questions -> alias-vs-newtype
- questions -> string-is-list
- closed-by -> commit:5f3be5b7
