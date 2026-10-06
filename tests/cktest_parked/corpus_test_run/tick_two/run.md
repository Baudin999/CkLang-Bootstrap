# Run — tick_two

The non-nesting gate for `Floor::tick` — the claim an earlier attempt at this
grain got wrong. Prose in `Main.ck`.

Two registrations, 20 ms and 50 ms, made back to back by `fn main`, driven by
the ONE recurrence in the entry shell. **exit: 62** is `fast*10 + slow` — six
fast fires and two slow ones — multiplied by three checks, so any one failing
yields 0:

- **both counts exact** (`f == 6 and s == 2`): the second registration exists
  and fired, which it could not if the first call had nested;
- **both registration calls together took under one fast interval**: they
  registered and returned. A `Floor::tick` that ran the recurrence itself would
  not let `main` reach the second call for 120 ms;
- **the run spanned at least six fast intervals of real time**: parked on
  `nanosleep` between fires, not delivered as a burst.

The two handlers are different functions, so the two registration sites compile
to two distinct arms of the static site-tag compare chain, and each captures its
own interval as its `id` — a dispatch that crossed the arms' captures could not
reach 62 either.

```run
exit: 62
```
