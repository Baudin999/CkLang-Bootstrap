mod Project

const name: String = "stdlib";
const deps: List<String> = [];

// The STANDARD LIBRARY's own instance roster. The stdlib is a program: it
// declares a `fn main` in `Bootstrap.ck` and compiles as its own app, so it
// declares its instances the way every program does, in `config`.
//
// IT IS ALSO THE ROSTER A TEST BINARY BOOTS (owner ruling #41, "a test binary
// is a program; one law, no shadow language"). The actors a test RUN needs are
// the stdlib's, not the app's: the verdict aggregator every `Assert::check`
// observes into. A `ckc test` closure reads this key ahead of the app's own,
// which makes the aggregator roster position 1 and boots it first.
//
// ON THE RUN PATH IT IS NEVER READ. The roster of an ordinary build is the app
// root's `config`; the injected stdlib's is not consulted, so every non-test
// program keeps the byte-identical binary owner ruling #34's opt-in law
// promises.
//
// One instance, because verdicts aggregate in ONE state. Two would be an
// unbroken tie (E0504) and zero would be nothing to service the sink (E0505).

config {
  instances: [
    (| AssertActor::AssertActor, 1 |),
  ],
}
