// raise_crash — the LC10 crash stone: an actor whose behavior raises with NO
// trap CRASHES, and that is a VALID outcome — provided the supervisor
// observes it and the meta stream records why
// (decisions-error-and-type-model.md §0). The run reports the crash: the
// stream carries `ActorCrashed { error, hint, site }` before the actor's
// `ActorDespawned { Crashed }`, and `ckc run` exits nonzero (101) instead of
// pretending the run was clean.

mod Main

trait Error { hint: String }

data CrashErr composes Error {
  Boom
}

actor Main {
  fn spawn() effect Panic {
    Panic::raise(CrashErr::Boom, "the behavior crashed on purpose");
  }
}
