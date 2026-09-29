// Main — the UNBROKEN-tie counterpart to the config_di corpus app (slice E1).
//
// Identical program and providers as config_di (StdoutLog + local NullLog make
// `Log` a two-provider interface), but this app ships NO `config.{env}.ck`. With
// no binding to break the tie, `Log::info` is a resolution ambiguity: the
// compiler must reject it with E0504 (docs/effects.md · "Resolving an effect to
// a provider"), never silently pick a provider and never reach codegen. This is
// the negative acceptance for the config tie-break: config present → runs
// (config_di); config absent → diagnostic (here).

mod Main

fn main() -> Unit effect Log {
  Log::info("this call is ambiguous without a config binding")
}
