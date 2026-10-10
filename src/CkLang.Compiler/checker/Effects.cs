using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The effects a program declares, the modules that provide each, and the provider each resolves to at compile time:
/// the one the config file chooses, else the only one. A provider answers every operation with a function of the
/// operation's name and exact parameter and result types, so a call to an operation is a static call to that function.
/// </summary>
public sealed class Effects
{
    private const string Separator = "`, `";
    private const string NoProviders = "no module does";

    /// <summary>An operation has no type parameters, so its provider answers it with its own types.</summary>
    private static readonly Dictionary<string, TypeRef?> Unbound = new(StringComparer.Ordinal);

    private readonly Dictionary<string, EffectDecl> _declared = new(StringComparer.Ordinal);
    private readonly Dictionary<string, List<ModuleDecl>> _providers = new(StringComparer.Ordinal);
    private readonly Dictionary<string, ConfigBinding> _chosen = new(StringComparer.Ordinal);
    private readonly string _configName;
    private readonly BoundNames _bound;

    /// <summary>The effects of <paramref name="files"/> and their providers, chosen by <paramref name="configuration"/>; it notes each name it binds in <paramref name="bound"/>.</summary>
    public Effects(IReadOnlyList<SourceFile> files, Configuration configuration, BoundNames bound)
    {
        _configName = configuration.Name;
        _bound = bound;
        foreach (var effect in files.SelectMany(file => file.Kinds.Effects))
        {
            Declare(effect);
        }

        foreach (var module in files.Select(file => file.Module).Where(module => module.Effect is not null))
        {
            Provide(module, module.Effect!);
        }

        foreach (var binding in configuration.File?.Bindings ?? [])
        {
            Choose(binding);
        }
    }

    public bool Declares(string effect) => _declared.ContainsKey(effect);

    /// <summary>Notes <paramref name="use"/>, the name of an effect this roster declares, bound to its declaration, for the agreement leg alone.</summary>
    public void Bind(Token use) => _bound.Settle(use, _declared[use.Text].Name);

    /// <summary>Whether <paramref name="effect"/> is the declaration this roster holds under its name.</summary>
    public bool Holds(EffectDecl effect) => _declared.GetValueOrDefault(effect.Name.Text) == effect;

    public void RequireProviders(IReadOnlyDictionary<string, IReadOnlyList<FnDecl>> modules, TypeResolver resolver)
    {
        foreach (var (effect, providers) in _providers)
        {
            foreach (var (provider, operation) in providers.SelectMany(provider =>
                _declared[effect].Operations.Select(operation => (provider, operation))))
            {
                RequireAnswer(provider, operation, modules[provider.Name.Text], resolver);
            }
        }
    }

    public void RequireOperation(string effect, PathSegment member)
    {
        var operation = _declared[effect].Operations.FirstOrDefault(operation => operation.Name.Text == member.Name.Text)
            ?? throw new DiagnosticException(member.File, member.Name.Span,
                $"the effect `{effect}` declares no operation `{member.Name.Text}`", "Call an operation the effect declares.");
        _bound.Settle(member.Name, operation.Name);
    }

    /// <summary>The module that answers <paramref name="effect"/>: the config file's choice, else its one provider.</summary>
    public string Provider(string effect, Node at)
    {
        if (_chosen.TryGetValue(effect, out var binding))
        {
            return binding.Provider.Text;
        }

        var providers = _providers.GetValueOrDefault(effect) ?? [];
        if (providers.Count == 0)
        {
            throw new DiagnosticException(at.File, at.Span, $"the effect `{effect}` has no provider",
                $"Declare a module that answers it, as in `mod Fixed provides {effect}`.", code: ErrorCodes.NoProvider);
        }

        return providers.Count == 1 ? providers[0].Name.Text : throw new DiagnosticException(at.File, at.Span,
            $"the effect `{effect}` has {providers.Count} providers, `{Names(providers)}`, and {_configName} chooses none",
            $"Choose one in {_configName}: `config {{ {effect} <- {providers[0].Name.Text} }}`.", code: ErrorCodes.SeveralProviders);
    }

    private static string Names(IEnumerable<ModuleDecl> modules) => string.Join(Separator, modules.Select(module => module.Name.Text));

    private static void RequireAnswer(ModuleDecl provider, FnDecl operation, IReadOnlyList<FnDecl> functions, TypeResolver resolver)
    {
        var name = operation.Name.Text;
        var answer = FunctionDeclarations.Named(functions, name)
            ?? throw new DiagnosticException(provider.File, provider.Effect!.Span,
                $"`{provider.Name.Text}` provides `{provider.Effect.Text}` but declares no function `{name}`, its operation",
                $"Write `fn {name}` with the operation's parameter and result types.");
        if (ImplSignatures.Mismatch(operation, answer, Unbound, resolver) is var (found, wanted))
        {
            throw new DiagnosticException(answer.File, answer.Name.Span,
                $"`{provider.Name.Text}::{name}` is `{found}`, but the operation `{provider.Effect!.Text}::{name}` is `{wanted}`",
                "A provider's function takes and answers exactly the operation's types.");
        }
    }

    private void Declare(EffectDecl effect)
    {
        if (!_declared.TryAdd(effect.Name.Text, effect))
        {
            throw new DiagnosticException(effect.File, effect.Name.Span, $"the effect `{effect.Name.Text}` is declared twice",
                "Declare each effect once.");
        }
    }

    private void Provide(ModuleDecl module, Token effect)
    {
        if (!Declares(effect.Text))
        {
            throw new DiagnosticException(module.File, effect.Span, $"`{module.Name.Text}` provides `{effect.Text}`, which is no effect",
                "Name an effect a module of this project declares.", code: ErrorCodes.UnknownEffect);
        }

        Bind(effect);
        var providers = _providers.TryGetValue(effect.Text, out var known) ? known : _providers[effect.Text] = [];
        if (providers.All(provider => provider.Name.Text != module.Name.Text))
        {
            providers.Add(module);
        }
    }

    private void Choose(ConfigBinding binding)
    {
        var effect = binding.Effect.Text;
        var providers = _providers.GetValueOrDefault(effect) ?? [];
        if (providers.All(provider => provider.Name.Text != binding.Provider.Text))
        {
            throw new DiagnosticException(binding.File, binding.Provider.Span,
                $"`{binding.Provider.Text}` does not provide `{effect}`; "
                + (providers.Count == 0 ? NoProviders : $"its providers are `{Names(providers)}`"),
                $"Bind a module declared `provides {effect}`.");
        }

        _bound.Module(binding.Provider, binding.Provider.Text);
        if (!_chosen.TryAdd(effect, binding))
        {
            throw new DiagnosticException(binding.File, binding.Effect.Span, $"{_configName} binds `{effect}` twice",
                "Choose one provider per effect.");
        }

        Bind(binding.Effect);
    }
}
