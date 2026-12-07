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

    private readonly IReadOnlyList<HirFile> _files;
    private readonly Dictionary<string, List<HirModule>> _providers = new(StringComparer.Ordinal);
    private readonly Dictionary<string, HirConfigBinding> _chosen = new(StringComparer.Ordinal);
    private readonly string _configName;
    private readonly ErrorSink _sink;

    /// <summary>
    /// The providers of the effects of <paramref name="files"/>, which <paramref name="configName"/> chooses between,
    /// each refusal reported into <paramref name="sink"/>.
    /// </summary>
    public Effects(IReadOnlyList<HirFile> files, string configName, ErrorSink sink)
    {
        _files = files;
        _configName = configName;
        _sink = sink;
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

    /// <summary>The mock the module <paramref name="module"/> holds, in any of its files, or null.</summary>
    public HirMock? Mock(string module) =>
        _files.Where(file => file.Module.Name.Text == module).SelectMany(file => file.Items).OfType<HirMock>().FirstOrDefault();

    /// <summary>
    /// Each module that provides an effect and holds a mock, with that effect and its mock, which stands in for the
    /// module's operations in a test's run.
    /// </summary>
    public IEnumerable<(HirModule Provider, HirEffect Effect, HirMock Mock)> Mocks()
    {
        foreach (var module in _files.Select(file => file.Module).DistinctBy(module => module.Name.Text))
        {
            if (module.Provides.Value is EffectSymbol provided && Mock(module.Name.Text) is { } mock)
            {
                yield return (module, provided.Effect, mock);
            }
        }
    }

    /// <summary>The function of the mock of <paramref name="provider"/> that answers the operation <paramref name="operation"/> in a test's run, or null when it holds no mock.</summary>
    public HirFn? Mocked(string provider, string operation) => Mock(provider)?.Functions.FirstOrDefault(fn => fn.Name.Text == operation);

    /// <summary>
    /// <paramref name="mock"/>, held by <paramref name="provider"/>, answers each operation of <paramref name="effect"/>
    /// with a function of its name and exact types, as the provider does, and holds no other function: a test's run
    /// calls the mock wherever it calls an operation. Both signatures are those the steps of <paramref name="phase"/> wrote.
    /// </summary>
    public void RequireMock(HirModule provider, HirEffect effect, HirMock mock, HirPhase phase)
    {
        var module = provider.Name.Text;
        foreach (var function in mock.Functions)
        {
            var name = function.Name.Text;
            var operation = effect.Operations.FirstOrDefault(each => each.Name.Text == name)
                ?? throw Refuse.At(_sink, function.Span, function.Name, $"the mock of `{module}` declares `{name}`, which is no operation of `{effect.Name.Text}`",
                    $"A mock holds one function for each operation of the effect its module provides, and no other.", ErrorCodes.MockOfNoOperation);
            if (ImplSignatures.Mismatch(operation, function, [], phase) is var (found, wanted))
            {
                throw Refuse.At(_sink, function.Span, function.Name,
                    $"the mock's `{name}` of `{module}` is `{found}`, but the operation `{effect.Name.Text}::{name}` is `{wanted}`",
                    "A mock's function takes and answers exactly the operation's types, as its provider's does.", ErrorCodes.MockMismatch);
            }
        }

        foreach (var operation in effect.Operations)
        {
            if (mock.Functions.All(function => function.Name.Text != operation.Name.Text))
            {
                throw Refuse.At(_sink, mock.Span, $"the mock of `{module}` answers no `{operation.Name.Text}`, an operation of `{effect.Name.Text}`",
                    $"Write `fn {operation.Name.Text}` in the mock, with the operation's parameter and result types: a test's run calls it in place of `{module}::{operation.Name.Text}`.",
                    ErrorCodes.MockMissesOperation);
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
            throw Refuse.At(_sink, binding.Span, binding.Provider,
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
            throw Refuse.At(_sink, at, $"the effect `{effect}` has no provider",
                $"Declare a module that answers it, as in `mod Fixed provides {effect}`.", ErrorCodes.NoProvider);
        }

        return providers.Count == 1 ? providers[0].Name.Text : throw Refuse.At(_sink, at,
            $"the effect `{effect}` has {providers.Count} providers, `{Names(providers)}`, and {_configName} chooses none",
            $"Choose one in {_configName}: `config {{ {effect} <- {providers[0].Name.Text} }}`.", ErrorCodes.SeveralProviders);
    }

    private static string Names(IEnumerable<HirModule> modules) => string.Join(Separator, modules.Select(module => module.Name.Text));

    /// <summary>
    /// <paramref name="provider"/> answers <paramref name="operation"/> of <paramref name="effect"/> with a function of
    /// its name and exact types, an operation having no type parameters, as the steps of <paramref name="phase"/> wrote both signatures.
    /// </summary>
    public void RequireAnswer(HirModule provider, HirEffect effect, HirFn operation, HirPhase phase)
    {
        var name = operation.Name.Text;
        var answer = Functions(provider.Name.Text).FirstOrDefault(fn => fn.Name.Text == name)
            ?? throw Refuse.At(_sink, provider.Span, provider.Effect!,
                $"`{provider.Name.Text}` provides `{effect.Name.Text}` but declares no function `{name}`, its operation",
                $"Write `fn {name}` with the operation's parameter and result types.");
        if (ImplSignatures.Mismatch(operation, answer, [], phase) is var (found, wanted))
        {
            throw Refuse.At(_sink, answer.Span, answer.Name,
                $"`{provider.Name.Text}::{name}` is `{found}`, but the operation `{effect.Name.Text}::{name}` is `{wanted}`",
                "A provider's function takes and answers exactly the operation's types.");
        }
    }
}
