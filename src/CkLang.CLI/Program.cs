using CkLang.CLI;

var startup = PhaseReport.SinceProcessStart(TimeProvider.System);
var (options, error) = Options.Parse(args);
if (options is null)
{
    return Verbs.Refuse(error);
}

if (!Verbs.ByName.TryGetValue(options.Verb, out var verb))
{
    return Verbs.Refuse($"unknown verb `{options.Verb}`");
}

return verb(options, startup);
