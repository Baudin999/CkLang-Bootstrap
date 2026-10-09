# Handoff: the rewrite of ckc, 2026-10-09

Range: `f05a60da..856d75c2`, about 59 code commits. The cktests went from 305 to 448.
Everything is on `visitors`, and `rewrite` points at the same commit.

## What was done

### How we worked

- Five read-only reviewers read the architecture first: checker, front end, flow with layout and lowering,
  IR with backend, and a gap analysis toward actors.
- Then one worker built one slice at a time.
- After each slice a fresh read-only checking agent read it. Its findings were fixed before the next slice.
- cka was ignored on the owner's word. Its 30 violations predate the session and the count is unchanged.
- Gate green means: build, layers, owners and every cktest pass.

### Eight correctness bugs from the review

Each was reproduced by a cktest before the fix.

- `ea293c74` checker: an arm that binds names cannot write a name its subject reads. A match binding aliased its
  subject; now refused with E0773.
- `3547b4c4` flow: a parameter of a leaf caller is no name to substitute. Nested leaf substitution dropped an
  argument's raise.
- `a356a20d` lowering: a body's tail is its destination only for a let of that body. A lambda tail naming an outer
  record wrote nothing.
- `78e54f99` lowering: a decided `is` test's subject does its work in value position too.
- `4e35709d` checker: Reach repeats its rounds until none adds a site. CallGraph.Reach depended on order.
- `b5f0405b` lowering: a `.` separates a symbol's module from its function. Two symbols collided.
- `b3e01e5d` lowering: a match loads its key at its first test. A whole-record or whole-list binding crashed the
  emitter.
- `4a56878d` x86: an unsigned comparison reads the unsigned conditions. They used signed condition codes.

### Test infrastructure

- `517398d8` `ckc test` runs every cktest in memory, in one process. One cktest parser, one source loader.
  The run went from 139 s to 2 s.
- `e52dfed7` the compiler tests run in one throwaway Alpine container pinned to the E-cores. Without Docker the
  leg refuses.
- `eac99c97` a test compiles once for every verb.

### Primitives from the ground up

Decided with the owner. Graph nodes: `project:type-flows-down`, `project:never-lose-precision`,
`project:shift-amount-any-integer`.

- A literal takes its type from its place: `2bd4e049`. An operator over literals alone does too: `9845c736`.
  So does a literal at a pinned generic place: `cd7d9736`.
- Widening is implicit and every narrowing is written `::<T>`: `3bce63e1`. A pinned argument is exactly its type,
  never widened: `5ed3f9e7`. That holds through branches: `1e938c43`.
- Unary minus, bit-not and negative literals: `1d684f5e`. One decision starts an integer literal: `75575662`.
- `&&` and `||` short-circuit as the `if` that Operators.ck writes: `49366962`. The parser builds that `if` once,
  on the node: `20faed02`. In a condition they jump on their operands and build no Bool: `cc9d62da`.
- `&&` and `||` narrow through a type test: `168a873b`.
- A field of the one variant a test leaves is readable, as in `if s is Circle && s.r > 2`: `b068e928`.
- A test of a ruled-out case is refused with E0721. A read with no variant left is refused with E0776: `5ce7ae58`.
- A shift amount may be any integer type: `79ba064e`. This is 200 impl rows in Prelude.ck.
- Integer literals read hex, binary and `_` separators: `d505f79d`. A malformed number is one refused token,
  E0008 or E0011.
- A known value past the 64-bit word is refused with E0777 instead of crashing: `1295459d`. A call fold refuses it
  only at the result it lowers: `856d75c2`.
- `ckc check` only checks and no longer lowers: `7057ba35`.

### Coherence and the roster

- `d98411fa` two generic impls at one key clash, E0709. A type parameter is one type across a key.
- `448ec38b` a generic method's type parameter is one type across its operands.
- `031154fc` every type kind answers what it holds, through the Substitution visitor.
- `e37ee574` the trait roster finds an impl by its key. The shift rows had made the duplicate check quadratic.
  The leg is back to about 3 s.

### Structure from the reviews

- `57580d60` and `a299b74c`: `Writes` owns every refusal of a `with mut`.
- `8ea991de` each piece of the recent slices lives once.
- `84925cd8` one check says a parameter is the trait's type parameter, bare.
- `02a5c5a4` one rule for where a payload sits.
- `9b05edc2` an impl has one written name.
- Smaller follow-ups: `79f5289c`, `fe0abe28`, `5923c5cc`, `8651a8b1`, `7378824d`, `6780fdbe`.

## What is not so good

- The structural root cause from the review is untouched. The checker hands later phases the AST plus side tables
  such as `Variants`, `Lengths` and `Through`. Each consumer dispatches on them again. There is no typed checked
  tree, and each new feature reaches for one more table.
- Specialisation is computed in several places: CallGraph pinnings, NameTable and Substitution in lowering, and
  flow per site. There is no single instance concept.
- There is no IR verifier and no golden assembly or IR output. The gate sees run results by exit code, flow lines
  and memory lines. It never sees the emitted code.
- Every raise exits 101, whatever its kind.
- Prelude.ck holds 200 shift impl rows. They are correct and fast enough now. The table wants guarded generic
  impls, and a test pins "never a guarded impl".
- The stdlib's impls are checked again for every compilation. That is about 1 s of the 3 s leg.
- cka has 30 violations the owner chose to ignore. Several fixes grew existing violations instead of adding new
  ones.
- `Loop` changed its signature three times in a row, A to B and back to A. It is settled and closed.
- The Floor leaf guards, `T is …` and `N is …`, are not enforced at a leaf call. Only the type-argument count is.
- A cktest that crashes or hangs now stops the whole `ckc test` run, because it runs in process.
- Leftovers from earlier sessions remain: 18 `worktree-agent-*` worktrees, `worktree-console-stdlib`,
  `merge-stage`, `wip_v2`, and the stash `slice7-wip` from 2026-10-08.

## What still needs to be done

### The queue

In order. Each slice is followed by a checking agent and its fix round.

1. Refuse a known raise when one operand is known, such as `a / 0` or `a << 64`. Drop the run-time checks that a
   known operand already proves safe.
2. Make a `const` readable in a function body. Today it is unbound there.
3. One exit code per raise kind.
4. u64 lowering: overflow by carry with `jc`, `mul`, and values above i64 MAX. Then lift E0777 for u64.
5. The full bit-shifting suite:
   - `<<` raises when bits are lost, plus a named wrapping shift.
   - A logical right shift on signed values.
   - Rotate left and rotate right.
   - Popcount, leading zero count and trailing zero count.

### After the queue

- Char and float literals.
- `Unit`, expression statements and IO. A program cannot print yet.
- The structural work before actors: a typed checker output instead of side tables, one instance concept,
  an IR verifier and golden assembly.

### Open questions for the owner

Each carries the brain's recommendation.

- Is the stdlib self-contained, so a stdlib impl may not name a program type? Recommended yes. It unlocks checking
  the stdlib once per process.
- Is a value past the compiler's word, E0777, refused in dead code and in functions never reached? Today yes.
  Recommended only where lowered, because it is a compiler limit and not a raise.
- A dot-call `a.both(b)` chooses its impl by the receiver alone. Two impls that differ only after the receiver are
  ambiguous, and the program writes the path. Recommended keep, since it follows type-flows-down.
- A test of the last case left, `else if s is Dot` with only Dot left, is accepted. Recommended keep.
- Guarded generic impls such as `impl<N> Shl<i8, N, i8> where N is …` instead of 200 rows. Recommended: raise it
  when a second table of that shape appears.
- Narrowing through `!(a && b)`, by desugaring `&&` to a real `if`. This changes error codes.

### Decided this session

- `byte` stays a newtype that marks text.
