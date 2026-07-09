// primes — the first COMPUTATIONAL-SCALE stone (the Primes drag-race seed):
// the sieve of Eratosthenes to 1,000,000 in pure CkLang over the Memory
// floor — ~3.1M `while<N>` iterations (2,122,048 strikes + the 999,999-step
// count walk + the 999-step factor walk) over a 1,000,001-byte flag region,
// a scale no other stone reaches. The design constraints ARE the landed
// language: no integer `/` or `%` (a sieve needs neither — the factor walk
// stops at `f * f < 1000001` and strikes advance by `j + f`), no bit ops
// (one BYTE per flag through the `::<u8>` width — `os_acquire` zero-fills,
// so 0 = prime candidate, 1 = struck composite, and acquiring limit+1 bytes
// makes the number BE its index), and no allocation inside any loop (one
// 64-byte scratch region acquired up front holds every memory-held cursor —
// the Clock.ck scratch-passing shape; the flags region is NOT the arena).
//
// Every property is an exact-value check (the mailbox_ring proof-chain
// pattern) — a broken sieve and a lucky count break DIFFERENT checks:
//
//   1. `count == 78498` — pi(10^6), the load-bearing known value;
//   2. `top == 0` — 999,983, the largest prime under the limit, is
//      UNMARKED (striking starts at f*f, so no prime is ever struck);
//   3. `comp == 1` — 999,981 = 3 * 333,327, a composite two below it, IS
//      marked (f = 3's strike walk reached the top of the region);
//   4. `two == 0` — 2 survives (the first strike is 4 = 2*2, never 2);
//   5. `four == 1` — 4 is struck (the very first strike landed).
//
// Every `while<N>` bound is the loop's exact arithmetic, not a guess: the
// factor walk runs f = 2..1000 = 999 passes; the longest strike walk is
// f = 2's, (1000000 - 4)/2 + 1 = 499,999 passes; the count walk runs
// i = 2..1000000 = 999,999 passes. Distinct failure exit codes (1..5) land
// every broken property on its own exit; all five hold -> exit 42. Gated by
// `ck_driver/tests/primes_run.rs`.

mod Main

// Strike the multiples of `f` (from f*f, stepping by f) in the flag region —
// IF `f` itself is still unmarked (a marked `f` is composite: its multiples
// were already struck by a smaller prime factor, so its start is pushed past
// the limit and the walk body never runs — the conditional lives in the
// start VALUE, keeping the loop guard a plain compare). The cursor is the
// caller's scratch word at offset 8 (no acquisition here — this fn runs
// inside the factor walk).
fn strike(flags: Region, scratch: Region, f: Int) -> Unit {
  let marked = Memory::load::<u8>(Memory::handle_at::<u8>(flags, f));
  let start = match marked == 0::<u8> {
    true  -> f * f
    false -> 1000001
  };
  Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 8), start);
  while<499999> Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 8)) < 1000001 {
    let j = Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 8));
    Memory::store::<u8>(Memory::handle_at::<u8>(flags, j), 1::<u8>);
    Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 8), j + f);
  }
}

fn main() -> Int {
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
    let flag = Memory::load::<u8>(Memory::handle_at::<u8>(flags, i));
    let inc = match flag == 0::<u8> {
      true  -> 1
      false -> 0
    };
    let c = Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 24));
    Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 24), c + inc);
    Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 16), i + 1);
  }
  let count = Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 24));
  let top = Memory::load::<u8>(Memory::handle_at::<u8>(flags, 999983));
  let comp = Memory::load::<u8>(Memory::handle_at::<u8>(flags, 999981));
  let two = Memory::load::<u8>(Memory::handle_at::<u8>(flags, 2));
  let four = Memory::load::<u8>(Memory::handle_at::<u8>(flags, 4));
  Memory::os_release(scratch, 64);
  Memory::os_release(flags, 1000001);
  match count == 78498 {
    true -> match top == 0::<u8> {
      true -> match comp == 1::<u8> {
        true -> match two == 0::<u8> {
          true -> match four == 1::<u8> {
            true  -> 42
            false -> 5
          }
          false -> 4
        }
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
