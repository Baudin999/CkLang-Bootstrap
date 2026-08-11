# Run — clock_tick

Carried over from the retired `clock_tick_run.rs`, which asserted this by hand.

The **`MA3b` `Clock.ck`** gate (`plan.md` row 14c's second checkpoint): the
tick stone — a registered 30 ms tick delivers FOUR ordinary messages
through the pure-CkLang `Mailbox.ck` ring, `fn main` driving `Clock.ck`
directly (no scheduler exists yet — `MA3c` builds it ON this), the CPU
PARKED between ticks (`Time::sleep` → `nanosleep`(35); nothing spins), and
the tick count as the exit code.

Three assertions carry the checkpoint:

- **exit 4** — four genuine tick payloads drained FIFO from the mailbox
(`corpus/clock_tick`: register "every 30 ms enqueue 7", `defer` the
deregister — the tick-lifecycle law — then park / `check_due` / drain in
a bounded `while<64>`).
- **freestanding** — the sibling-gate properties: empty `NEEDED`, empty
`nm -u`, no libc/`ck_rt` symbols, low KB. The time pair rides the same
inline syscall trampoline as every other leaf.
- **wall-clock ≥ N×interval (120 ms), measured around the container
exec** — the parked-not-spinning proxy. Four 30 ms periods are REAL
TIME: a burst delivery (a broken park) finishes in a few ms and lands
FAR below the bound; the honest `docker exec` overhead (~tens of ms)
only ADDS to the measured span, so only the LOWER bound is asserted —
deliberate slack, per the checkpoint statement. The timed run re-execs
the already-linked binary so compile time never pollutes the figure.

Docker + host binutils are hard requirements, so this is not `#[ignore]`d;
a process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 4
```
