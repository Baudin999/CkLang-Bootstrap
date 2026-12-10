using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The effects a program declares, the modules that provide each, and the provider each resolves to at compile time:
/// the one the config file chooses, else the only one. A provider answers every operation with a function of the
/// operation's name and exact parameter and result types, so a call to an operation is a static call to that function.
/// A module that provides several effects names the effect before each function that answers one of its operations,
/// `fn File::remove`, and its mock does so too.
/// Which effect each name refers to, the resolver settled, and refused where it names none.
/// </summary>
public sealed class Effects
{
    private const string Separator = "`, `";

    private readonly IReadOnlyList<HirFile> _files;
    private readonly Providers _providers;
    private readonly IReadOnlyDictionary<string, string> _chosen;
    private readonly string _configName;
    private readonly ErrorSink _sink;

    /// <summary>
    /// The effects <paramref name="providers"/> answer, in <paramref name="files"/>, the stdlib's units and the project's
    /// `.ck` files, whose bodies answer them, which <paramref name="configName"/> chooses between:
    /// <paramref name="chosen"/> holds the module it lists for an effect, by the effect's name. Each refusal is reported
    /// into <paramref name="sink"/>.
    /// </summary>
    public Effects(IReadOnlyList<HirFile> files, Providers providers, string configName,
        IReadOnlyDictionary<string, string> chosen, ErrorSink sink)
    {
        _files = files;
        _providers = providers;
        _configName = configName;
        _chosen = chosen;
        _sink = sink;
    }

    /// <summary>
    /// The effects of the stdlib's <paramref name="units"/>, whose providers are <paramref name="providers"/>, with no
    /// config to choose between them. The stdlib's check holds its providers to their effects with these, and reads its
    /// bodies with no providers at all: each project's config chooses the provider of an effect, so an operation the
    /// stdlib calls has none. Each refusal is reported into <paramref name="sink"/>.
    /// </summary>
    public static Effects Unchosen(IReadOnlyList<HirFile> units, Providers providers, ErrorSink sink) =>
        new(units, providers, string.Empty, new Dictionary<string, string>(), sink);

    /// <summary>
    /// The steps that hold each provider that <paramref name="holds"/> to the effect it provides, as the steps of
    /// <paramref name="phase"/> wrote the signatures: each operation it answers, and its mock, when it holds one. The
    /// stdlib's check holds the stdlib's providers once, and each project's check its own.
    /// </summary>
    public IEnumerable<Checking.Step> Steps(HirPhase phase, Func<HirNode, bool> holds)
    {
        foreach (var (provider, effect, operation) in Answers().Where(answer => holds(answer.Provider)))
        {
            yield return new Checking.Step(null, () => RequireAnswer(provider, effect, operation, phase));
        }

        foreach (var (provider, mock) in Mocks().Where(mocked => holds(mocked.Provider)))
        {
            yield return new Checking.Step(null, () => RequireMock(provider, mock, phase));
        }
    }

    /// <summary>
    /// Each module that provides an effect and holds a mock, once however many effects it provides, with its mock, which
    /// stands in for the module's operations in a test's run.
    /// </summary>
    private IEnumerable<(HirModule Provider, HirMock Mock)> Mocks()
    {
        foreach (var module in Provided().Select(provided => provided.Module).Distinct())
        {
            if (module.Mock.Value is { } mock)
            {
                yield return (module, mock);
            }
        }
    }

    /// <summary>
    /// The function of the module <paramref name="provider"/> that answers the operation <paramref name="operation"/> of
    /// <paramref name="effect"/>, or null when it declares none.
    /// </summary>
    public HirFn? Answer(string provider, string effect, string operation)
    {
        return Functions(provider).FirstOrDefault(fn => Answers(fn, effect, operation));
    }

    /// <summary>
    /// The function of the mock of <paramref name="provider"/>, a module that provides <paramref name="effect"/>, that
    /// answers its operation <paramref name="operation"/> in a test's run, or null when the provider holds no mock.
    /// </summary>
    public HirFn? Mocked(string provider, string effect, string operation)
    {
        return Module(provider)?.Mock.Value?.Functions.FirstOrDefault(fn => Answers(fn, effect, operation));
    }

    /// <summary>
    /// Whether <paramref name="fn"/> answers <paramref name="operation"/> of <paramref name="effect"/>: it bears the
    /// operation's name, and names that effect before it or none. The resolver holds a provider of several effects to
    /// name the effect, and one of one effect to name none, so a program it accepts answers each operation with one function.
    /// </summary>
    private static bool Answers(HirFn fn, string effect, string operation)
    {
        if (fn.Name.Text != operation)
        {
            return false;
        }

        if (fn.Answers is null)
        {
            return true;
        }

        return fn.Answers.Text == effect;
    }

    /// <summary>
    /// The name <paramref name="provider"/> knows the function that answers <paramref name="operation"/> of
    /// <paramref name="effect"/> by: the operation's name, after the effect's when the module provides several.
    /// </summary>
    private static string Key(HirModule? provider, string effect, string operation)
    {
        if (provider is { Effects.Count: > 1 })
        {
            return Syntax.Path(effect, operation);
        }

        return operation;
    }

    /// <summary>Each module that provides an effect, with each effect it provides, in the order of the providers.</summary>
    private IEnumerable<(HirModule Module, HirEffect Effect)> Provided()
    {
        foreach (var provider in _providers.Effects.SelectMany(_providers.Of).Distinct())
        {
            var module = Module(provider);
            if (module is null)
            {
                continue;
            }

            foreach (var provided in module.Provides.Value.OfType<EffectSymbol>())
            {
                yield return (module, provided.Effect);
            }
        }
    }

    /// <summary>The `mod` line of the module named <paramref name="name"/>, or null when no file declares it.</summary>
    private HirModule? Module(string name) =>
        _files.Select(file => file.Module).FirstOrDefault(module => module.Name.Text == name);

    /// <summary>
    /// <paramref name="mock"/>, held by <paramref name="provider"/>, answers each operation of each effect the provider
    /// provides with a function of its name and exact types, as the provider does: a test's run calls the mock wherever
    /// it calls an operation. A function of the mock that bears no operation's name and names no effect is the test's
    /// alone, which a test calls by its path, as `StdioConsole::mock.feed(line)`. Both signatures are those the steps of
    /// <paramref name="phase"/> wrote.
    /// </summary>
    private void RequireMock(HirModule provider, HirMock mock, HirPhase phase)
    {
        var module = provider.Name.Text;
        IReadOnlyList<HirEffect> effects = [.. provider.Provides.Value.OfType<EffectSymbol>().Select(provided => provided.Effect)];
        var named = string.Join(Separator, effects.Select(effect => effect.Name.Text));
        foreach (var function in mock.Functions)
        {
            var answered = Answered(effects, function);
            if (answered is null && function.Answers is null)
            {
                continue;
            }

            var (effect, operation) = answered
                ?? throw Refuse.At(_sink, function.Span, function.Name, $"the mock of `{module}` declares `{function.Key}`, which is no operation of `{named}`",
                    $"Name an operation of `{named}` after the effect, or write `fn {function.Name.Text}` alone for a function a test sets the mock up with.",
                    ErrorCodes.AnswersUnprovidedEffect);
            if (ImplSignatures.Mismatch(operation, function, [], phase) is var (found, wanted))
            {
                throw Refuse.At(_sink, function.Span, function.Name,
                    $"the mock's `{function.Key}` of `{module}` is `{found}`, but the operation `{effect.Name.Text}::{operation.Name.Text}` is `{wanted}`",
                    "A mock's function takes and answers exactly the operation's types, as its provider's does.", ErrorCodes.MockMismatch);
            }
        }

        foreach (var effect in effects)
        {
            foreach (var operation in effect.Operations)
            {
                var key = Key(provider, effect.Name.Text, operation.Name.Text);
                if (!mock.Functions.Any(function => Answers(function, effect.Name.Text, operation.Name.Text)))
                {
                    throw Refuse.At(_sink, mock.Span, $"the mock of `{module}` answers no `{key}`, an operation of `{effect.Name.Text}`",
                        $"Write `fn {key}` in the mock, with the operation's parameter and result types: a test's run calls it in place of `{module}::{key}`.",
                        ErrorCodes.MockMissesOperation);
                }
            }
        }
    }

    /// <summary>
    /// The effect of <paramref name="effects"/>, those a provider provides, and its operation, that
    /// <paramref name="function"/> answers by its name: the one effect's, or the effect it names before its name when the
    /// provider provides several; null when it answers none.
    /// </summary>
    private static (HirEffect Effect, HirFn Operation)? Answered(IReadOnlyList<HirEffect> effects, HirFn function)
    {
        foreach (var effect in effects)
        {
            if (function.Answers is { } named && named.Text != effect.Name.Text)
            {
                continue;
            }

            if (effect.Operations.FirstOrDefault(operation => operation.Name.Text == function.Name.Text) is { } operation)
            {
                return (effect, operation);
            }
        }

        return null;
    }

    /// <summary>The functions the project's module <paramref name="module"/> gives a body, across all its `.ck` files.</summary>
    public IEnumerable<HirFn> Functions(string module) =>
        _files.Where(file => file.Module.Name.Text == module).SelectMany(file => file.Items).OfType<HirFn>();

    /// <summary>Each module that provides an effect, with each operation of that effect, which it answers.</summary>
    private IEnumerable<(HirModule Provider, HirEffect Effect, HirFn Operation)> Answers()
    {
        foreach (var (module, effect) in Provided())
        {
            foreach (var operation in effect.Operations)
            {
                yield return (module, effect, operation);
            }
        }
    }

    /// <summary>The module that answers <paramref name="effect"/>: the config file's choice, else its one provider; refused at <paramref name="at"/>.</summary>
    public string Provider(string effect, HirSpan at)
    {
        if (_chosen.TryGetValue(effect, out var chosen))
        {
            return chosen;
        }

        var providers = _providers.Of(effect);
        if (providers.Count == 0)
        {
            throw Refuse.At(_sink, at, $"the effect `{effect}` has no provider",
                $"Declare a module that answers it, as in `mod Fixed provides {effect}`.", ErrorCodes.NoProvider);
        }

        if (providers.Count == 1)
        {
            return providers[0];
        }

        throw Refuse.At(_sink, at,
            $"the effect `{effect}` has {providers.Count} providers, `{string.Join(Separator, providers)}`, and {_configName} chooses none",
            $"Choose one in {_configName}: `{ConfigDesugaring.EffectsField}: [ {effect} {{ {ConfigDesugaring.ProviderField}: {providers[0]} }} ]`.",
            ErrorCodes.SeveralProviders);
    }

    /// <summary>
    /// <paramref name="provider"/> answers <paramref name="operation"/> of <paramref name="effect"/> with a function of
    /// its name and exact types, an operation having no type parameters, as the steps of <paramref name="phase"/> wrote both signatures.
    /// </summary>
    private void RequireAnswer(HirModule provider, HirEffect effect, HirFn operation, HirPhase phase)
    {
        var name = Key(provider, effect.Name.Text, operation.Name.Text);
        var answer = Answer(provider.Name.Text, effect.Name.Text, operation.Name.Text)
            ?? throw Refuse.At(_sink, provider.Span, provider.Effects.First(provided => provided.Text == effect.Name.Text),
                $"`{provider.Name.Text}` provides `{effect.Name.Text}` but declares no function `{name}`, its operation",
                $"Write `fn {name}` with the operation's parameter and result types.", ErrorCodes.ProviderMissesOperation);
        if (ImplSignatures.Mismatch(operation, answer, [], phase) is var (found, wanted))
        {
            throw Refuse.At(_sink, answer.Span, answer.Name,
                $"`{provider.Name.Text}::{name}` is `{found}`, but the operation `{effect.Name.Text}::{name}` is `{wanted}`",
                "A provider's function takes and answers exactly the operation's types.", ErrorCodes.ProviderSignature);
        }
    }
}
