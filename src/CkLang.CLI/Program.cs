using CkLang.CLI;

var startup = PhaseReport.SinceProcessStart(TimeProvider.System);
var (options, error) = Options.Parse(args);
if (options is null)
{
    return Verbs.Refuse(error);
}

return Verbs.ByName.TryGetValue(options.Verb, out var verb) ? verb(options with { Startup = startup }) : Verbs.Refuse($"unknown verb `{options.Verb}`");
