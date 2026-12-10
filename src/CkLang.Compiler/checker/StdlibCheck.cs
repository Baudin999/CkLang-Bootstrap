using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The check of the stdlib, once, whole, which every project's check extends: the stdlib's types, its `Int` and
/// `Bool`, its types as <see cref="Checking.Types"/> says, the answers and the mock of each of its providers, each of
/// its constants, each method of its impls, each field of a mock's state and each free function with a body and each
/// function of a mock. Its providers are checked with it: a project's config only chooses which one an effect uses.
/// </summary>
public sealed class StdlibCheck
{
    private readonly HirProgram _hir;
    private readonly HirFile _types;

    /// <summary>How the stdlib was lexed, by which a claim of `Literal` names only a marker a literal is written with.</summary>
    private readonly LexerRules _rules;
    private readonly ErrorSink _sink;
    private readonly Checking _checking;
    private CheckedProgram? _program;
    private StdlibTypes? _stdlibTypes;
    private Constants? _constants;
    private TypeResolver? _resolver;

    /// <summary>
    /// The check of <paramref name="hir"/>, the stdlib's program, lexed by <paramref name="rules"/>, whose unit
    /// <paramref name="types"/> declares the types every program needs, every refusal reported into
    /// <paramref name="sink"/>. The driver runs its <see cref="Steps"/> in its <see cref="Pass"/>.
    /// </summary>
    public StdlibCheck(HirProgram hir, HirFile types, LexerRules rules, ErrorSink sink)
    {
        _hir = hir;
        _types = types;
        _rules = rules;
        _sink = sink;
        _checking = new Checking(hir, sink, []);
    }

    /// <summary>The pass the steps run in, which abandons what a step refused and ends the check.</summary>
    public Checking Pass => _checking;

    /// <summary>
    /// What the check settled, which every project's check extends, once its pass ended; null when a fatal step
    /// refused.
    /// </summary>
    public CheckedStdlib? Settled()
    {
        if (!_checking.Settled)
        {
            return null;
        }

        return new CheckedStdlib(_program!, _types, _constants!, _resolver!, _checking.Abandoned);
    }

    /// <summary>Each step of the stdlib's check, made as the steps before it ran, so a step reads what they settled.</summary>
    public IEnumerable<Checking.Step> Steps()
    {
        var units = _hir.Stdlib;
        var effects = Effects.Unchosen(units, new Providers([]), _sink);
        yield return new Checking.Step(null, () => _stdlibTypes = StdlibTypes.Of(units, _sink), Fatal: true);
        if (_checking.Stopped)
        {
            yield break;
        }

        var items = units.SelectMany(unit => unit.Items).ToList();
        _constants = new Constants(new ConstantReads(items.OfType<HirConst>()), _sink);
        var widen = LanguageItems.Trait(units, LanguageNames.Widen);
        var literal = LanguageItems.Trait(units, LanguageNames.Literal);
        var roster = new TraitRoster(_checking.Phase, new HashSet<SourceText>(), widen, literal, StdlibDecimal.Of(_stdlibTypes!), _rules, _sink);
        _resolver = new TypeResolver(_stdlibTypes!, _checking.Phase, _constants, roster, _sink);
        var resolver = _resolver;
        var set = new RecordSet([.. items.OfType<HirValueType>().Where(type => type.Head.Generics is not null)], resolver);
        yield return new Checking.Step(null, () =>
        {
            var language = LanguageItems.Of(resolver, _types, _sink);
            var widening = new Widening(set, roster, widen, _checking.Phase);
            _program = new CheckedProgram(_hir, _checking.Phase, set, roster, widening, literal, language,
                new CallGraph(_checking.Phase, _sink), new KnownValues(_checking.Phase, roster, widening, _sink));
            _checking.Calls = _program.Calls;
        }, Fatal: true);
        if (_checking.Stopped)
        {
            yield break;
        }

        var checker = new TypeChecker(_program!, resolver, effects, [.. items.OfType<HirTrait>()], _sink);
        _constants.Begin(checker, _program!, resolver);
        foreach (var step in _checking.Types(units, resolver, roster, program: false))
        {
            yield return step;
        }

        foreach (var leaf in items.OfType<HirFn>().Where(fn => fn.Syscall is not null && _checking.Read(fn)))
        {
            yield return new Checking.Step(leaf, () => KernelLeaves.Declare(leaf, _program!, _sink));
        }

        var provided = Effects.Unchosen(units, _hir.Providers, _sink);
        foreach (var step in provided.Steps(_checking.Phase, _ => true))
        {
            yield return step;
        }

        foreach (var constant in items.OfType<HirConst>().Where(_checking.Read))
        {
            yield return new Checking.Step(constant, () => _constants.Check(constant));
        }

        foreach (var method in _checking.StdlibMethods())
        {
            yield return new Checking.Step(method, () => checker.Fn(method));
        }

        var mocks = items.OfType<HirMock>().ToList();
        foreach (var field in mocks.SelectMany(mock => mock.State.Fields).Where(_checking.Read))
        {
            yield return new Checking.Step(field, () => checker.StateField(field));
        }

        foreach (var body in _checking.StateBodies().Where(_checking.Read))
        {
            yield return new Checking.Step(body, () => checker.Fn(body));
        }

        foreach (var mock in mocks.Where(mock => mock.Functions.All(_checking.Read)))
        {
            yield return new Checking.Step(mock, () => checker.RequireChanged(mock.State));
        }
    }
}
