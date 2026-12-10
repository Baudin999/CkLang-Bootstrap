using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Hir;

/// <summary>
/// Who provides which effect: each module whose `mod … provides` line names an effect, under each effect it names, grouped by that name as the line
/// writes it, in the order the files come. It is the one record of the providers: the config's types offer them, and the
/// checker resolves each operation to one of them.
/// </summary>
public sealed class Providers
{
    private readonly Dictionary<string, List<string>> _modules = new(StringComparer.Ordinal);
    private readonly List<string> _effects = [];

    /// <summary>The providers <paramref name="files"/> declare, each module once however many files it has.</summary>
    public Providers(IReadOnlyList<SourceFile> files)
    {
        foreach (var module in files.Select(file => file.Module))
        {
            foreach (var effect in module.Effects.Select(provided => provided.Name.Text))
            {
                Add(effect, module.Name.Text);
            }
        }
    }

    /// <summary>Notes that the module <paramref name="module"/> provides <paramref name="effect"/>, once however many of its files say so.</summary>
    private void Add(string effect, string module)
    {
        if (!_modules.TryGetValue(effect, out var modules))
        {
            modules = [];
            _modules.Add(effect, modules);
            _effects.Add(effect);
        }

        if (!modules.Contains(module))
        {
            modules.Add(module);
        }
    }

    /// <summary>Each effect a module provides, in the order its first provider comes.</summary>
    public IReadOnlyList<string> Effects => _effects;

    /// <summary>The modules that provide <paramref name="effect"/>, in the order they come; none when no module does.</summary>
    public IReadOnlyList<string> Of(string effect) => _modules.GetValueOrDefault(effect) ?? [];
}
