using CkLang.CLI;

var startup = PhaseReport.SinceProcessStart(TimeProvider.System);
return Verbs.Command(args, startup, Invocation.Process());
