using CkLang.CLI;

var startup = PhaseReport.SinceProcessStart(TimeProvider.System);
var (options, error) = Options.Parse(args);
if (options is null)
{
    return Verbs.Refuse(error);
}

return Verbs.Dispatch(options, startup);
