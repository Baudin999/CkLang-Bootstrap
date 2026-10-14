using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The effects a program declares, the modules that provide each, and the provider each resolves to at compile time:
/// the one the config file chooses, else the only one. A provider answers every operation with a function of the
/// operation's name and exact parameter and result types, so a call to an operation is a static call to that function.
/// Which effect each name refers to, the resolver settled, and refused where it names none.
/// </summary>
public sealed class Effects
{
    private const string Separator = "`, `";
    private const string NoProviders = "no module does";

    /// <summary>An operation has no type parameters, so its provider answers it with its own types.</summary>
    private static readonly Dictionary<HirNode, HirType?> Unbound = [];

    private readonly IReadOnlyList<HirFile> _files;
    private readonly Dictionary<string, List<HirModule>> _providers = new(StringComparer.Ordinal);
    private readonly Dictionary<string, HirConfigBinding> _chosen = new(StringComparer.Ordinal);
    private readonly string _configName;

    /// <summary>The providers of the effects of <paramref name="files"/>, which <paramref name="configName"/> chooses between.</summary>
    public Effects(IReadOnlyList<HirFile> files, string configName)
    {
        _files = files;
        _configName = configName;
        foreach (var module in files.Select(file => file.Module))
        {
            if (module.Provides.Value is EffectSymbol effect)
            {
                var providers = _providers.TryGetValue(effect.Effect.Name.Text, out var known) ? known : _providers[effect.Effect.Name.Text] = [];
                if (providers.All(provider => provider.Name.Text != module.Name.Text))
                {
                    providers.Add(module);
                }
            }
        }
    }

    /// <summary>The functions the project's module <paramref name="module"/> declares, across all its files.</summary>
    public IEnumerable<HirFn> Functions(string module) =>
        _files.Where(file => file.Module.Name.Text == module).SelectMany(file => file.Items).OfType<HirFn>();

    /// <summary>
    /// Chooses the provider <paramref name="binding"/> of the config file binds its effect to, which must provide it. A
    /// binding the resolver refused, of no effect or no module, or of an effect bound before, is refused already.
    /// </summary>
    public void Choose(HirConfigBinding binding)
    {
        if (Refuse.Resolved(binding.EffectSymbol.Value) is not EffectSymbol || Refuse.Resolved(binding.ProviderSymbol.Value) is not ModuleSymbol)
        {
            throw new ReportedRefusal();
        }

        var effect = binding.Effect.Text;
        var providers = _providers.GetValueOrDefault(effect) ?? [];
        if (providers.All(provider => provider.Name.Text != binding.Provider.Text))
        {
            throw Refuse.At(binding.Span, binding.Provider,
                $"`{binding.Provider.Text}` does not provide `{effect}`; "
                + (providers.Count == 0 ? NoProviders : $"its providers are `{Names(providers)}`"),
                $"Bind a module declared `provides {effect}`.");
        }

        if (!_chosen.TryAdd(effect, binding))
        {
            throw new ReportedRefusal();
        }
    }

    /// <summary>Each module that provides an effect, with each operation of that effect, which it answers.</summary>
    public IEnumerable<(HirModule Provider, HirEffect Effect, HirFn Operation)> Answers() =>
        _files.Select(file => file.Module).Where(module => module.Provides.Value is EffectSymbol)
            .DistinctBy(module => module.Name.Text)
            .SelectMany(module => ((EffectSymbol)module.Provides.Value!).Effect.Operations.Select(operation =>
                (module, ((EffectSymbol)module.Provides.Value!).Effect, operation)));

    /// <summary>The module that answers <paramref name="effect"/>: the config file's choice, else its one provider; refused at <paramref name="at"/>.</summary>
    public string Provider(string effect, HirSpan at)
    {
        if (_chosen.TryGetValue(effect, out var binding))
        {
            return binding.Provider.Text;
        }

        var providers = _providers.GetValueOrDefault(effect) ?? [];
        if (providers.Count == 0)
        {
            throw Refuse.At(at, $"the effect `{effect}` has no provider",
                $"Declare a module that answers it, as in `mod Fixed provides {effect}`.", ErrorCodes.NoProvider);
        }

        return providers.Count == 1 ? providers[0].Name.Text : throw Refuse.At(at,
            $"the effect `{effect}` has {providers.Count} providers, `{Names(providers)}`, and {_configName} chooses none",
            $"Choose one in {_configName}: `config {{ {effect} <- {providers[0].Name.Text} }}`.", ErrorCodes.SeveralProviders);
    }

    private static string Names(IEnumerable<HirModule> modules) => string.Join(Separator, modules.Select(module => module.Name.Text));

    /// <summary>
    /// <paramref name="provider"/> answers <paramref name="operation"/> of <paramref name="effect"/> with a function of
    /// its name and exact types, which <paramref name="resolver"/> reads.
    /// </summary>
    public void RequireAnswer(HirModule provider, HirEffect effect, HirFn operation, TypeResolver resolver)
    {
        var name = operation.Name.Text;
        var answer = Functions(provider.Name.Text).FirstOrDefault(fn => fn.Name.Text == name)
            ?? throw Refuse.At(provider.Span, provider.Effect!,
                $"`{provider.Name.Text}` provides `{effect.Name.Text}` but declares no function `{name}`, its operation",
                $"Write `fn {name}` with the operation's parameter and result types.");
        if (ImplSignatures.Mismatch(operation, answer, Unbound, resolver) is var (found, wanted))
        {
            throw Refuse.At(answer.Span, answer.Name,
                $"`{provider.Name.Text}::{name}` is `{found}`, but the operation `{effect.Name.Text}::{name}` is `{wanted}`",
                "A provider's function takes and answers exactly the operation's types.");
        }
    }
}
