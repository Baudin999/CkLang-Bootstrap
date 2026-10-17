// LiteralDSL.ck — the grammar the "exotic" literals are written in.
//
// A world-type (`Color`, `Money`, `Geo`, `Date`, …) claims its literal syntax with a
// `Literal<T>` trait: markers + a `pattern` + a `from_literal` fold (see the claims in
// `Types.ck`). THIS file declares the `pattern` language itself — the closed, bounded-
// regular DSL those patterns are spelled in, plus the claim vocabulary (`Marker`,
// `Pattern`, `Captures`, the `Literal` trait).
//
// It is CONTENT, in CkLang. The Rust lexer is a GENERIC, content-free bounded-regular
// engine that reads this file and knows nothing about `Color` or `Money`
// (plan_literals §0 — "content in CkLang, a generic engine in Rust"; the floor-drift
// lock at the front end). The forbidden thing — a Rust `# → Color` map — never exists;
// what exists is this grammar + a `Types`-derived claim table (plan_literals §5).
//
// THE LINE (plan_literals §1): a literal is a REGULAR language — finite structure, no
// recursion, no nesting, linear scan, no backtracking. That boundary is why literals
// may live in the lexer at all; anything context-free is the PARSER's, a separate
// phase. So this DSL is EXACTLY as expressive as literals require and no more —
// bounded-everything applied to lexing itself.
//
// Target-state: a ROOT unit (like `Operators.ck`), always-linked and read by the
// bounded-regular engine built in plan.md slice 8. Owner decisions embodied here
// (2026-07-11): the built-in class set is `digit hex alpha alnum sign ws`; integer
// captures are `Int`; there is no whole-lexeme alternation, no recursion, no `*`.

mod LiteralDSL

// ═══════════════════════════════════════════════════════════════════════════
//  The claim vocabulary — a `newtype` claims a literal by composing `Literal<T>`.
//  FORM A (Types.ck): the claimed type is the trait PARAMETER (`Literal<Color>`);
//  there is ONE impl syntax, `impl Literal<T>` — no `impl … for …` anywhere.
// ═══════════════════════════════════════════════════════════════════════════

data    Marker   { Prefix(String), Suffix(String), Embedded(String) }   // a positioned trigger
newtype Pattern  = String<256>       // a bounded-regular grammar source (the backtick DSL below)

// `Captures` is NOT one fixed type: per claim, the checker SYNTHESIZES a structural
// record from the pattern's named captures (the capture-typing table below) and types
// `from_literal`'s parameter with it. Declared here as the trait's parameter slot; the
// concrete field shape is per-impl (e.g. `(| rgb: Int, a: Option<Int> |)` for Color).
newtype Captures = String            // placeholder slot; concrete shape synthesized per pattern

trait Literal<T> {
   const markers: List<Marker, 4>          // ≥1 lexically-unambiguous triggers
   const pattern: Pattern                  // the payload grammar (bounded regular, below)
   fn    from_literal(caps: Captures) -> T // captures → representation; foldable (plan_literals §5)
}

// ═══════════════════════════════════════════════════════════════════════════
//  Character classes — the closed built-in set. Each is a set of inclusive byte
//  ranges the engine matches ONE input char against. This is the CONTENT the engine
//  reads; there are NO user-defined classes (that would unbound the DSL). A new class
//  is a new `const` HERE + the engine; an arch-test pins the set closed (the sibling
//  of the closed `intrinsic.<op>` registry and the closed scalar-leaf set).
// ═══════════════════════════════════════════════════════════════════════════

record  CharRange { lo: Char, hi: Char }        // an inclusive range [lo, hi]
newtype CharClass = List<CharRange, 8>          // a bounded set of ranges

const digit: CharClass = [ CharRange('0', '9') ];
const hex:   CharClass = [ CharRange('0', '9'), CharRange('a', 'f'), CharRange('A', 'F') ];
const alpha: CharClass = [ CharRange('a', 'z'), CharRange('A', 'Z') ];
const alnum: CharClass = [ CharRange('0', '9'), CharRange('a', 'z'), CharRange('A', 'Z') ];
const sign:  CharClass = [ CharRange('+', '+'), CharRange('-', '-') ];
const ws:    CharClass = [ CharRange(' ', ' '), CharRange('\t', '\t') ];

// ═══════════════════════════════════════════════════════════════════════════
//  The closed grammar-form set — every node of a `pattern` is EXACTLY one of these.
//  The Rust engine implements this set and nothing else; a new form is a variant HERE
//  + the engine, pinned closed by an arch-test. NO whole-lexeme alternation, NO
//  recursion, NO unbounded `*` — those are the parser's, one rung up (§1).
//
//  Surface spelling (inside a backtick `pattern`)          → form
//    digit  hex  alpha  alnum  sign  ws                    → Class   (bareword class name)
//    'x'                                                    → Char    (single quoted char)
//    a b                                                    → Seq     (juxtaposition)
//    'N' | 'S'                                              → Alt     (finite, single-char)
//    p{k}   p{k,m}                                          → Repeat  (bounded repetition)
//    p?                                                     → Optional
//    p+                                                     → OneOrMore  (bounded by capture width)
//    <name: p>                                              → Capture (named → caps.name)
//    digit+ sep ','                                         → Sep     (separators, scanned+stripped)
//    <barewordref>                                          → a `const` sub-pattern (composed)
// ═══════════════════════════════════════════════════════════════════════════

data Form {
   Class(CharClass),               // match one char in the class
   Char(Char),                     // match one literal char verbatim
   Seq(List<Form, 16>),            // sequence of sub-forms, in order
   Alt(List<Char, 8>),             // finite single-char alternation: a char in the set
   Repeat(Form, u16, u16),         // p{k,m}: k..=m repetitions (p{k} is k..=k)
   Optional(Form),                 // p?: 0 or 1
   OneOrMore(Form),                // p+: 1..=bound (bound taken from the capture's target width)
   Capture(String, Form),          // <name: p>
   Sep(Form, Char),                // p sep 'c': the run scanned with 'c' separators, which are stripped
}

// ═══════════════════════════════════════════════════════════════════════════
//  CAPTURE TYPING — the rule that gives `caps.<name>` its type so a `from_literal`
//  body type-checks. Each `<name: p>` becomes a field on the synthesized `Captures`
//  record, typed by p's SHAPE. The checker applies this at settle-time; it is a
//  compile-time rule, like `Floor.ck`'s `(float, size) → clif`. The closed table:
//
//    p's shape                              caps.name : type    parsed as
//    ─────────────────────────────────────  ─────────────────   ──────────────────
//    digit{k} / digit+ / digit{k,m} (±sep)  Int                 decimal, seps stripped
//    hex{k} / hex+                          Int                 hexadecimal
//    digit+ '.' digit+   (decimal shape)    Float               f64 parse
//    a single Char / an Alt of chars        Char                the matched char
//    alpha+ / alnum+                        String<N>           the matched substring
//    p?  (Optional)                         Option<T>           None if absent (unwrap with match)
//    a `const` sub-pattern reference        that sub-pattern's inferred type
//
//  Integer captures are `Int` (i64) so the arithmetic bodies self-type cleanly (owner
//  default, 2026-07-11 — flip to `u64` here if unsigned is wanted).
//
//  `from_literal(caps) -> T` — the MEANING (captures → the rep) — is a FOLDABLE-
//  SUBLANGUAGE function declared per type in `Types.ck` (plan_literals §5: capture
//  fields + Prelude arithmetic + const-folding `if`/`match` + the constructor;
//  NO loops, NO I/O, NO allocation), so a CONSTANT literal folds to `iconst`(s) at
//  compile time by the value-type law (plan_values_02 §4a). (`??` removed from the
//  fold sublanguage — owner ruling 2026-07-19: today it would require Rust growth
//  (the lexer glyph table — the novel-glyph lexer is open debt #48), so Option
//  handling is const-folding match; `??` may return only as pure CkLang content —
//  an `Operators.ck` row + a `Prelude` trait impl, zero Rust — once the glyph
//  vocabulary is content-driven.)
// ═══════════════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════════════
//  Sub-patterns compose as ordinary `const Pattern`s — pure CkLang, referenced by
//  bareword inside a `<name: …>` capture. Their capture type is their shape's type
//  (the table above): `NS`/`EW`/`IEC` → Char, `deg` → Float. Add your own the same way.
// ═══════════════════════════════════════════════════════════════════════════

const NS:  Pattern = `'N' | 'S'`;               // Char
const EW:  Pattern = `'E' | 'W'`;               // Char
const deg: Pattern = `digit+ '.' digit+`;       // Float
const IEC: Pattern = `'K' | 'M' | 'G' | 'T'`;   // Char — the binary-prefix letter of `KiB`..`TiB`


// ═══════════════════════════════════════════════════════════════════════════
//  THE MATCHER — `LiteralDSL.ck` interpreting its own grammar (plan_literals
//  slice 8b-ii). This is the engine: a bounded, span-based lockstep walk of a
//  pattern's SOURCE text against candidate text, authored in the RouteParser
//  idiom (spans over bytes, `while<N>` bounded loops, `let mut` cursors, single-
//  return helpers so no multi-word value crosses a fn boundary — debt #50). It
//  is run at compile time by the generic bounded evaluator (`ck_types::bounded_
//  eval`); stage 2 compiles it natively (the self-host seam). NO pattern content
//  lives in Rust — the grammar is HERE, interpreted from the pattern bytes.
//
//  Conditionals are written as surface `if` (debt #64 is closed). It desugars
//  to a two-arm `match` in `ck_resolve`'s `lower/if_lower.rs`, and the bounded
//  evaluator interprets the desugared shape, so the two spellings are the same
//  program — `in_class` and `ident_code` below are `else if` chains because a
//  classification READS as one, not because anything forced the change.
//  Match arms use `->`; no unary negative literals (`0 - 1`);
//  same-precedence operator chains are parenthesized (E0146). BOUNDS (bounded-
//  everything): the pattern/text walks are `while<256>` (a `Pattern` is
//  `String<256>` and a literal lexeme is a single short token, far under 256
//  bytes); an identifier scan is `while<32>` (a class/bareword name is ≤8 bytes);
//  a repeat count is `while<8>` (≤3 digits); a quoted-char byte compare is
//  `while<8>` (a UTF-8 char is ≤4 bytes). Overrunning a bound RAISES
//  IterationBound::Exceeded (MA1.2), never spins.
// ═══════════════════════════════════════════════════════════════════════════

// One byte of `r` at offset `i`, as an `Int` in 0..255 (a genuine `u8` load
// widened to the Int arithmetic domain). Callers fence `i < len` before reading.
fn cb(r: Region, i: Int) -> Int = Floor::load::<u8>(Floor::address_at(r, i::usize))::Int

// The closed character-class predicate set (plan_literals §3) — each classifies
// ONE byte, beside the declarative `const CharClass` specs above (which remain
// the SPEC these implement). ASCII code points inline: '0'=48 '9'=57 'a'=97
// 'f'=102 'z'=122 'A'=65 'F'=70 'Z'=90 '+'=43 '-'=45 ' '=32 tab=9.
fn is_digit(b: Int) -> Bool = b >= 48 && b <= 57
fn is_hex(b: Int)   -> Bool = ((b >= 48 && b <= 57) || (b >= 97 && b <= 102)) || (b >= 65 && b <= 70)
fn is_alpha(b: Int) -> Bool = (b >= 97 && b <= 122) || (b >= 65 && b <= 90)
fn is_alnum(b: Int) -> Bool = is_digit(b) || is_alpha(b)
fn is_sign(b: Int)  -> Bool = b == 43 || b == 45
fn is_ws(b: Int)    -> Bool = b == 32 || b == 9

// Does byte `b` belong to class `code`? 0=digit 1=hex 2=alpha 3=alnum 4=sign
// 5=ws — the closed set, dispatched over an `else if` chain (no Int-literal
// match, keeping exhaustiveness trivial: the trailing `else` is total).
fn in_class(code: Int, b: Int) -> Bool =
  if code == 0 { is_digit(b) }
  else if code == 1 { is_hex(b) }
  else if code == 2 { is_alpha(b) }
  else if code == 3 { is_alnum(b) }
  else if code == 4 { is_sign(b) }
  else { is_ws(b) }

// Skip unquoted separator spaces in `r` from `i` (Seq juxtaposition), returning
// the first non-space index (fenced by `len`).
fn skip_ws(r: Region, len: Int, i: Int) -> Int {
  let mut j: Int = i;
  while<256> j < len && cb(r, j) == 32 {
    mut j with j + 1;
  }
  j
}

// The first index >= `start` in `r` whose byte equals `target`, or `len` if none
// (the `&&` fences the load at `< len`). The capture-structure scan (`:` = 58,
// `>` = 62) and the char-close scan (`'` = 39).
fn find_byte(r: Region, len: Int, start: Int, target: Int) -> Int {
  let mut j: Int = start;
  while<256> j < len && cb(r, j) != target {
    mut j with j + 1;
  }
  j
}

// The index past the identifier (letters) starting at `ps`, fenced by `pe`.
fn ident_end(pat: Region, ps: Int, pe: Int) -> Int {
  let mut i: Int = ps;
  while<32> i < pe && is_alpha(cb(pat, i)) {
    mut i with i + 1;
  }
  i
}

// Classify the identifier at `ps`: a class code 0..5 (digit/hex/alpha/alnum/
// sign/ws), a shipped bareword sub-pattern (6=deg, 7=NS, 8=EW, 9=IEC), or -1 unknown.
// By leading-byte (+ a distinguishing byte where two names share a prefix:
// 'd'igit vs 'd'eg on byte 1; 'al'pha vs 'al'num on byte 2). 'd'=100 'i'=105
// 'h'=104 'a'=97 'p'=112 's'=115 'w'=119 'N'=78 'E'=69 'I'=73.
fn ident_code(pat: Region, ps: Int) -> Int {
  let c0 = cb(pat, ps);
  if c0 == 100 {
    if cb(pat, ps + 1) == 105 { 0 } else { 6 }
  } else if c0 == 104 {
    1
  } else if c0 == 97 {
    if cb(pat, ps + 2) == 112 { 2 } else { 3 }
  } else if c0 == 115 {
    4
  } else if c0 == 119 {
    5
  } else if c0 == 78 {
    7
  } else if c0 == 69 {
    8
  } else if c0 == 73 {
    9
  } else {
    0 - 1
  }
}

// Parse a small decimal (a `{k}` repeat count, ≤3 digits) at `i`. Digit-
// accumulate only (`acc*10 + d`), no `/`/`%` (debt #51); stops at the first
// non-digit (`}` = 125).
fn parse_num(pat: Region, i: Int) -> Int {
  let mut j: Int = i;
  let mut acc: Int = 0;
  while<8> is_digit(cb(pat, j)) {
    mut acc with (acc * 10) + (cb(pat, j) - 48);
    mut j with j + 1;
  }
  acc
}

// Greedily match class-`code` chars in `txt` from `qi`, up to `max`, returning
// the count matched (0 if none). Callers enforce the minimum.
fn class_run(txt: Region, txt_len: Int, qi: Int, code: Int, max: Int) -> Int {
  let mut k: Int = 0;
  while<256> ((qi + k) < txt_len && k < max) && in_class(code, cb(txt, qi + k)) {
    mut k with k + 1;
  }
  k
}

// Match a `p sep 'c'` run (`digit+ sep ','`): a class run with `sepc` separators
// interspersed, starting with a class char. Returns the WHOLE run span length
// (separators INCLUDED — stripping is the `from_literal` Int parse's job,
// plan_literals §3); a trailing separator is trimmed. -1 if no leading class char.
fn sep_run(txt: Region, txt_len: Int, qi: Int, code: Int, sepc: Int) -> Int {
  match qi < txt_len && in_class(code, cb(txt, qi)) {
    false -> 0 - 1
    true -> {
      let mut k: Int = 1;
      while<256> (qi + k) < txt_len && (in_class(code, cb(txt, qi + k)) || cb(txt, qi + k) == sepc) {
        mut k with k + 1;
      }
      match cb(txt, (qi + k) - 1) == sepc { true -> k - 1  false -> k }
    }
  }
}

// After a class `+`, is the tail ` sep 'c'`? Returns the separator byte `c`, or
// -1 if the `+` is a plain OneOrMore. ('s'=115 'e'=101 'p'=112, `'`=39.)
fn sep_char(pat: Region, i0: Int, pe: Int) -> Int {
  let i = skip_ws(pat, pe, i0);
  match ((i + 3 <= pe && cb(pat, i) == 115) && cb(pat, i + 1) == 101) && cb(pat, i + 2) == 112 {
    false -> 0 - 1
    true -> {
      let j = skip_ws(pat, pe, i + 3);
      match j < pe && cb(pat, j) == 39 { true -> cb(pat, j + 1)  false -> 0 - 1 }
    }
  }
}

// Match a class identifier + its quantifier (`hex{6}`, `digit{2}`, `digit+`,
// `digit+ sep ','`) against `txt` from `qi`. Returns the matched text length, or
// -1. `{k}` is exact; `+` is OneOrMore (or Sep if ` sep 'c'` follows). '{'=123
// '+'=43.
fn class_quant(pat: Region, ps: Int, pe: Int, txt: Region, txt_len: Int, qi: Int, code: Int) -> Int {
  let ide = ident_end(pat, ps, pe);
  let q = cb(pat, ide);
  match q == 123 {
    true -> {
      let k = parse_num(pat, ide + 1);
      let got = class_run(txt, txt_len, qi, code, k);
      match got == k { true -> k  false -> 0 - 1 }
    }
    false -> match q == 43 {
      true -> {
        let sepc = sep_char(pat, ide + 1, pe);
        match sepc >= 0 {
          true  -> sep_run(txt, txt_len, qi, code, sepc)
          false -> {
            let n = class_run(txt, txt_len, qi, code, 256);
            match n >= 1 { true -> n  false -> 0 - 1 }
          }
        }
      }
      false -> 0 - 1
    }
  }
}

// Match the shipped `deg` sub-pattern (`digit+ '.' digit+`, a Float shape)
// against `txt` from `qi`. Returns the matched length or -1. ('.'=46.)
fn deg_match(txt: Region, txt_len: Int, qi: Int) -> Int {
  let n1 = class_run(txt, txt_len, qi, 0, 256);
  match n1 >= 1 {
    false -> 0 - 1
    true -> {
      let dot = qi + n1;
      match dot < txt_len && cb(txt, dot) == 46 {
        false -> 0 - 1
        true -> {
          let n2 = class_run(txt, txt_len, dot + 1, 0, 256);
          match n2 >= 1 { true -> (n1 + 1) + n2  false -> 0 - 1 }
        }
      }
    }
  }
}

// Match a two-char single-char alternation (`'a' | 'b'`, the shipped `NS`/`EW`
// barewords) against `txt` from `qi`. Returns 1 or -1.
fn alt2(txt: Region, txt_len: Int, qi: Int, a: Int, b: Int) -> Int {
  match qi < txt_len {
    false -> 0 - 1
    true -> {
      let c = cb(txt, qi);
      match c == a || c == b { true -> 1  false -> 0 - 1 }
    }
  }
}

// Match a four-char single-char alternation (the shipped `IEC` bareword,
// `'K' | 'M' | 'G' | 'T'`) against `txt` from `qi`. Returns 1 or -1.
fn alt4(txt: Region, txt_len: Int, qi: Int, a: Int, b: Int, c: Int, d: Int) -> Int {
  match qi < txt_len {
    false -> 0 - 1
    true -> {
      let x = cb(txt, qi);
      match (x == a || x == b) || (x == c || x == d) { true -> 1  false -> 0 - 1 }
    }
  }
}

// Match one capture's inner pattern `pat[ps0..pe)` against `txt` from `qi`.
// Returns the matched text length, or -1. Dispatches on the inner's leading
// identifier: a class + quantifier, or a shipped bareword (deg / NS / EW / IEC).
// 'N'=78 'S'=83 'E'=69 'W'=87 'K'=75 'M'=77 'G'=71 'T'=84.
fn inner_match(pat: Region, ps0: Int, pe: Int, txt: Region, txt_len: Int, qi: Int) -> Int {
  let ps = skip_ws(pat, pe, ps0);
  let code = ident_code(pat, ps);
  match code == 6 {
    true -> deg_match(txt, txt_len, qi)
    false -> match code == 7 {
      true -> alt2(txt, txt_len, qi, 78, 83)
      false -> match code == 8 {
        true -> alt2(txt, txt_len, qi, 69, 87)
        false -> match code == 9 {
          true -> alt4(txt, txt_len, qi, 75, 77, 71, 84)
          false -> match code >= 0 {
            true  -> class_quant(pat, ps, pe, txt, txt_len, qi, code)
            false -> 0 - 1
          }
        }
      }
    }
  }
}

// Match a quoted literal char `pat[pi]='...'` (single- OR multi-byte UTF-8, e.g.
// `°` = 0xC2 0xB0) against `txt` from `qi`. Returns the char's byte length on a
// match, or -1. The content is the bytes between the quotes (`'`=39). `pat_len`
// fences the closing-quote scan.
fn char_match(pat: Region, pat_len: Int, pi: Int, txt: Region, txt_len: Int, qi: Int) -> Int {
  let cq = find_byte(pat, pat_len, pi + 1, 39);
  let n = cq - (pi + 1);
  match (qi + n) <= txt_len {
    false -> 0 - 1
    true -> {
      let mut k: Int = 0;
      let mut good: Int = 1;
      while<8> k < n && good == 1 {
        let eq = match cb(pat, (pi + 1) + k) == cb(txt, qi + k) { true -> 1  false -> 0 };
        mut good with good * eq;
        mut k with k + 1;
      }
      match good == 1 { true -> n  false -> 0 - 1 }
    }
  }
}

// THE WALK. Match `txt` (length `txt_len`) against pattern SOURCE `pat` (length
// `pat_len`) in a single lockstep pass, writing each capture's (offset, len)
// span (two `Int` words = 16 bytes, the RouteParser stride) into `caps`. Returns
// the capture COUNT on a full match (pattern AND text consumed), or -1 on any
// mismatch. A top-level item is a quoted char (`'x'` = 39) or a capture
// (`<name: p>` = 60, optionally `?` = 63); unquoted spaces separate items.
fn match_literal(pat_pos: Region, pat_len: Int, txt_pos: Region, txt_len: Int, caps: Region) -> Int {
  let mut pi: Int = 0;
  let mut qi: Int = 0;
  let mut cc: Int = 0;
  let mut ok: Int = 1;
  while<256> ok == 1 && pi < pat_len {
    let sp = skip_ws(pat_pos, pat_len, pi);
    mut pi with sp;
    match pi < pat_len {
      false -> { }
      true -> {
        let c = cb(pat_pos, pi);
        match c == 39 {
          true -> {
            let m = char_match(pat_pos, pat_len, pi, txt_pos, txt_len, qi);
            match m >= 0 {
              true -> {
                mut qi with qi + m;
                mut pi with (pi + m) + 2;
              }
              false -> {
                mut ok with 0;
              }
            }
          }
          false -> match c == 60 {
            true -> {
              let colon = find_byte(pat_pos, pat_len, pi, 58);
              let gt = find_byte(pat_pos, pat_len, pi, 62);
              let opt = match cb(pat_pos, gt + 1) == 63 { true -> 1  false -> 0 };
              let iend = (gt + 1) + opt;
              let m = inner_match(pat_pos, colon + 1, gt, txt_pos, txt_len, qi);
              match m >= 0 {
                true -> {
                  let o0: Int = cc * 16;
                  let o1: Int = (cc * 16) + 8;
                  Floor::store::<Int>(Floor::address_at(caps, o0::usize), qi);
                  Floor::store::<Int>(Floor::address_at(caps, o1::usize), m);
                  mut qi with qi + m;
                  mut cc with cc + 1;
                  mut pi with iend;
                }
                false -> match opt == 1 {
                  true -> {
                    mut pi with iend;
                  }
                  false -> {
                    mut ok with 0;
                  }
                }
              }
            }
            false -> {
              mut ok with 0;
            }
          }
        }
      }
    }
  }
  match (ok == 1 && pi >= pat_len) && qi == txt_len { true -> cc  false -> 0 - 1 }
}

// The settle-time sibling: walk the pattern ONLY and emit, per capture in order,
// a one-word type tag into `out` (8-byte stride). Tag numbering (plan_literals
// §3 capture-typing): 0=Int, 1=Float, 2=Char, 3=String<N>; an Optional capture
// (`>?`) adds 10 (Option<Int>=10, Option<Float>=11, Option<Char>=12,
// Option<String>=13). Returns the capture COUNT. This is what slice 8c's
// capture-synthesis calls.
fn inner_tag(pat: Region, ps0: Int, pe: Int) -> Int {
  let ps = skip_ws(pat, pe, ps0);
  let code = ident_code(pat, ps);
  match code == 6 { true -> 1  false ->
  match (code == 7 || code == 8) || code == 9 { true -> 2  false ->
  match code == 0 || code == 1 { true -> 0  false ->
  match code == 2 || code == 3 { true -> 3  false -> 0 - 1 }}}}
}

fn capture_shape(pat_pos: Region, pat_len: Int, out: Region) -> Int {
  let mut pi: Int = 0;
  let mut cc: Int = 0;
  while<256> pi < pat_len {
    let c = cb(pat_pos, pi);
    match c == 60 {
      true -> {
        let colon = find_byte(pat_pos, pat_len, pi, 58);
        let gt = find_byte(pat_pos, pat_len, pi, 62);
        let opt = match cb(pat_pos, gt + 1) == 63 { true -> 1  false -> 0 };
        let base = inner_tag(pat_pos, colon + 1, gt);
        let tag = base + (opt * 10);
        let o: Int = cc * 8;
        Floor::store::<Int>(Floor::address_at(out, o::usize), tag);
        mut cc with cc + 1;
        mut pi with (gt + 1) + opt;
      }
      false -> {
        mut pi with pi + 1;
      }
    }
  }
  cc
}
