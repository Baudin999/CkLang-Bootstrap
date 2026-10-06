using CkLang.CLI;

var (options, error) = Options.Parse(args);
if (options is null)
{
    return Verbs.Refuse(error);
}

return Verbs.ByName.TryGetValue(options.Verb, out var verb) ? verb(options) : Verbs.Refuse($"unknown verb `{options.Verb}`");
