// primes_actor — the sieve of Eratosthenes to 1,000,000, now HOSTED IN AN
// ACTOR instead of a bare `fn main`. Same computation as `corpus/primes`,
// same exact-value proof chain — but because an actor boots, the floor
// stamps `ActorSpawned` → `ActorDespawned` on the meta stream, so `ckc run`
// reports the HONEST meta-observed app runtime (first spawn → last despawn),
// not the `round-trip − docker-exec-baseline` estimate a bare `fn main`
// forces. That estimate is a difference of two ~30 ms docker-exec
// measurements whose few-ms jitter swamps the sub-millisecond sieve; the
// meta span is measured INSIDE the container and pays none of that overhead.
//
// The five properties are unchanged from `corpus/primes`, but the bare
// `fn main` exit codes (1..5 / 42) become CRASH-OR-CLEAN raises (the
// actor_state / scheduler_tick idiom): each broken property raises its own
// `SieveBroken` variant with an AI-readable hint, and a clean run is exit 0.
// A raise carries strictly more than an opaque exit code — the hint says
// which invariant broke and why — so the actor form is also the richer
// diagnostic form.
//
//   1. count      == 78498 — pi(10^6), the load-bearing known value;
//   2. flags[999983] == 0  — the largest prime under the limit is UNMARKED;
//   3. flags[999981] == 1  — 999,981 = 3 * 333,327 (a composite two below it)
//                            IS marked (f = 3's strike walk reached the top);
//   4. flags[2]     == 0  — 2 survives (the first strike is 4 = 2*2);
//   5. flags[4]     == 1  — 4 is struck (the very first strike landed).
//
// The sieve itself is byte-for-byte the `corpus/primes` algorithm: no `/` or
// `%` (the factor walk stops at `f * f < 1000001`, strikes advance by `j + f`),
// one BYTE per flag through `::<U8>` (`os_acquire` zero-fills, so 0 = prime
// candidate, 1 = struck composite), no allocation inside any loop (one 64-byte
// scratch holds every cursor; the flag region is NOT the arena).

mod Main

trait Error { hint: String }

// One error shape, one variant per broken invariant (grep-friendly): a broken
// sieve and a lucky count trip DIFFERENT variants, each with its own hint.
data SieveBroken composes Error {
  Count,
  TopStruck,
  CompMissed,
  TwoStruck,
  FourMissed,
}

// Strike the multiples of `f` (from f*f, stepping by f) in the flag region —
// IF `f` itself is still unmarked (a marked `f` is composite: its multiples
// were already struck by a smaller prime factor, so its start is pushed past
// the limit and the walk body never runs — the conditional lives in the start
// VALUE, keeping the loop guard a plain compare). The cursor is the caller's
// scratch word at offset 8.
fn strike(flags: Region, scratch: Region, f: Int) -> Unit {
  let marked = Memory::load::<U8>(Memory::handle_at::<U8>(flags, f));
  let start = match marked == 0 {
    true  -> f * f
    false -> 1000001
  };
  Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 8), start);
  while<499999> Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 8)) < 1000001 {
    let j = Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 8));
    Memory::store::<U8>(Memory::handle_at::<U8>(flags, j), 1::<U8>);
    Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 8), j + f);
  }
}

// The five crash-or-clean guards — each returns 0 when its invariant holds and
// raises its own variant otherwise (the scheduler_tick `verify` shape: the
// `raise` op sits in the `false` arm, unifying Nothing with Int).
fn want_count(count: Int) -> Int {
  match count == 78498 {
    true  -> 0
    false -> Panic::raise(SieveBroken::Count, "the sieve counted a wrong number of primes under 1,000,000 — pi(10^6) is exactly 78,498; a mis-struck multiple or a mis-walked count loop moved the total")
  }
}

fn want_top_prime(top: Int) -> Int {
  match top == 0 {
    true  -> 0
    false -> Panic::raise(SieveBroken::TopStruck, "999,983 (the largest prime under 1,000,000) was struck as composite — striking must start at f*f, so no prime is ever marked; a strike walk started too low")
  }
}

fn want_comp_struck(comp: Int) -> Int {
  match comp == 1 {
    true  -> 0
    false -> Panic::raise(SieveBroken::CompMissed, "999,981 = 3 * 333,327 (a composite two below the top prime) was left unmarked — f = 3's strike walk must reach the top of the region; the strike loop stopped short")
  }
}

fn want_two_prime(two: Int) -> Int {
  match two == 0 {
    true  -> 0
    false -> Panic::raise(SieveBroken::TwoStruck, "2 was struck as composite — the first strike is 4 = 2*2, never 2; a strike walk started at f instead of f*f")
  }
}

fn want_four_struck(four: Int) -> Int {
  match four == 1 {
    true  -> 0
    false -> Panic::raise(SieveBroken::FourMissed, "4 was left unmarked — 4 = 2*2 is the very first strike; the factor walk never ran or never struck")
  }
}

actor Main {
  spawn() -> Unit {
    let flags = Memory::os_acquire(1000001);
    let scratch = Memory::os_acquire(64);
    // Scratch words: [0] the factor f, [8] strike's j, [16] the count walk's
    // i, [24] the running prime count.
    Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 0), 2);
    while<999> Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 0)) * Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 0)) < 1000001 {
      let f = Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 0));
      strike(flags, scratch, f);
      Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 0), f + 1);
    }
    Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 16), 2);
    while<999999> Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 16)) < 1000001 {
      let i = Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 16));
      let flag = Memory::load::<U8>(Memory::handle_at::<U8>(flags, i));
      let inc = match flag == 0 {
        true  -> 1
        false -> 0
      };
      let c = Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 24));
      Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 24), c + inc);
      Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 16), i + 1);
    }
    let count = Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 24));
    // Flags are U8, which cannot cross a function boundary in the current
    // codegen frame (S1/FS4: String / Int / floor handles only), so fold each
    // flag byte to an Int marked-value (0 = unmarked, 1 = marked) right here —
    // flags only ever hold 0 or 1, so the fold is exact — then hand the Int to
    // the crash-or-clean guards.
    let top = match Memory::load::<U8>(Memory::handle_at::<U8>(flags, 999983)) == 0 {
      true  -> 0
      false -> 1
    };
    let comp = match Memory::load::<U8>(Memory::handle_at::<U8>(flags, 999981)) == 0 {
      true  -> 0
      false -> 1
    };
    let two = match Memory::load::<U8>(Memory::handle_at::<U8>(flags, 2)) == 0 {
      true  -> 0
      false -> 1
    };
    let four = match Memory::load::<U8>(Memory::handle_at::<U8>(flags, 4)) == 0 {
      true  -> 0
      false -> 1
    };
    Memory::os_release(scratch, 64);
    Memory::os_release(flags, 1000001);
    let g1 = want_count(count);
    let g2 = want_top_prime(top);
    let g3 = want_comp_struck(comp);
    let g4 = want_two_prime(two);
    let g5 = want_four_struck(four);
  }

  test {}
}
