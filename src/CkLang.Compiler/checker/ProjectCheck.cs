using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The check of one project over what the stdlib's check settled, which it extends and never writes: the items a
/// program may declare, the types of the stdlib's providers, which each project builds itself, and its own, its roots,
/// each provider's answers and mock, each constant of the providers and of the project, unless a size checked it
/// first, the config file's value, each field of a mock's state or an actor's, each body of the providers and of the
/// project, the recursion bound of each signature a header declares and that signature against the body it declares,
/// the call graph of the whole program once every body is read, the words each instance's call takes and each
/// function's recursion bound, the stdlib's among them, and that no type holds itself, once every instance of a generic
/// record or data type is made.
/// </summary>
public sealed class ProjectCheck
{
    private readonly HirProgram _hir;

    private readonly string _configName;
    private readonly IReadOnlyList<HirFn> _roots;
    private readonly ErrorSink _sink;

    /// <summary>What the stdlib's check settled, which this one extends.</summary>
    private readonly CheckedStdlib _stdlib;
    private readonly Checking _checking;
    private CheckedProgram? _program;

    /// <summary>
    /// The check of <paramref name="hir"/>, a project's program, over <paramref name="stdlib"/>, what the check of the
    /// stdlib it extends settled, whose effects <paramref name="configName"/> chooses the providers of, and whose runs
    /// start at <paramref name="roots"/>, `main` and every test, every refusal reported into <paramref name="sink"/>.
    /// The driver runs its <see cref="Steps"/> in its <see cref="Pass"/>.
    /// </summary>
    public ProjectCheck(CheckedStdlib stdlib, HirProgram hir, string configName, IReadOnlyList<HirFn> roots, ErrorSink sink)
    {
        _stdlib = stdlib;
        _hir = hir;
        _configName = configName;
        _roots = roots;
        _sink = sink;
        _checking = new Checking(hir, sink, stdlib.Abandoned);
    }

    /// <summary>The pass the steps run in, which abandons what a step refused and ends the check.</summary>
    public Checking Pass => _checking;

    /// <summary>What the check settled, once its pass ended; null when a fatal step refused.</summary>
    public CheckedProgram? Settled()
    {
        if (!_checking.Settled)
        {
            return null;
        }

        return _program;
    }

    /// <summary>Each step of the project's check, made as the steps before it ran, so a step reads what they settled.</summary>
    public IEnumerable<Checking.Step> Steps()
    {
        var files = _hir.Files;
        var sources = _hir.Sources;
        var units = _hir.Stdlib.Concat(files).ToList();
        foreach (var file in files)
        {
            foreach (var item in file.Items)
            {
                yield return new Checking.Step(item, () => ProgramItems.Require(item, file.Header, _sink));
            }
        }

        var chosen = _hir.Config?.Providers ?? new Dictionary<string, string>();
        var effects = new Effects([.. _hir.Stdlib, .. sources], _hir.Providers, _configName, chosen, _sink);
        var items = units.SelectMany(unit => unit.Items).ToList();
        var constants = _stdlib.Constants.Extend(new ConstantReads(items.OfType<HirConst>()), _sink);
        var settled = _stdlib.Program;
        var widen = LanguageItems.Trait(_hir.Stdlib, LanguageNames.Widen);
        var roster = settled.Roster.Extend(_checking.Phase, files.Select(file => file.Span.File).ToHashSet(), _sink);
        var resolver = _stdlib.Resolver.Extend(_checking.Phase, constants, roster, _sink);
        var set = new RecordSet([.. items.OfType<HirValueType>().Where(type => type.Head.Generics is not null)], resolver);
        var widening = new Widening(set, roster, widen, _checking.Phase);
        _program = new CheckedProgram(_hir, _checking.Phase, set, roster, widening, settled.Literal, settled.Items,
            settled.Calls.Extend(_checking.Phase, _sink), settled.Known.Extend(_checking.Phase, roster, widening, _sink));
        _checking.Calls = _program.Calls;
        var checker = new TypeChecker(_program, resolver, effects, [.. items.OfType<HirTrait>()], _sink);
        constants.Begin(checker, _program, resolver);
        foreach (var step in _checking.Types(_hir.Units, resolver, roster, program: false).Concat(_checking.Types(files, resolver, roster, program: true)))
        {
            yield return step;
        }

        foreach (var root in _roots.Where(_checking.Read))
        {
            yield return new Checking.Step(root, () => RequireRoot(root));
        }

        foreach (var step in Providers(effects))
        {
            yield return step;
        }

        foreach (var constant in _hir.Roots.SelectMany(file => file.Items).OfType<HirConst>().Where(_checking.Read))
        {
            yield return new Checking.Step(constant, () => constants.Check(constant));
        }

        if (_hir.Config is { } config && _checking.Read(config))
        {
            yield return new Checking.Step(config, () => checker.Config(config));
        }

        var mocks = sources.Concat(_hir.Units).SelectMany(file => file.Items).OfType<HirMock>().ToList();
        var states = sources.SelectMany(file => file.Items).OfType<HirState>();
        foreach (var field in mocks.Select(mock => mock.State).Concat(states).SelectMany(state => state.Fields).Where(_checking.Read))
        {
            yield return new Checking.Step(field, () => checker.StateField(field));
        }

        foreach (var item in _hir.Units.SelectMany(unit => unit.Items).Where(_checking.Read))
        {
            if (item is HirFn { Body: not null } fn)
            {
                yield return new Checking.Step(fn, () => checker.Fn(fn));
            }
            else if (item is HirImpl impl)
            {
                foreach (var method in impl.Methods.Where(_checking.Read))
                {
                    yield return new Checking.Step(method, () => checker.Fn(method));
                }
            }
        }

        foreach (var body in mocks.SelectMany(mock => mock.Functions).Where(_checking.Read))
        {
            yield return new Checking.Step(body, () => checker.Fn(body));
        }

        foreach (var mock in mocks.Where(mock => mock.Functions.All(_checking.Read)))
        {
            yield return new Checking.Step(mock, () => checker.RequireChanged(mock.State));
        }

        foreach (var item in sources.SelectMany(file => file.Items).Where(_checking.Read))
        {
            if (item is HirFn fn)
            {
                yield return new Checking.Step(fn, () => checker.Fn(fn));
            }
            else if (item is HirImpl impl)
            {
                foreach (var method in impl.Methods.Where(_checking.Read))
                {
                    yield return new Checking.Step(method, () => checker.Fn(method));
                }
            }
        }

        foreach (var file in sources)
        {
            foreach (var state in file.Items.OfType<HirState>())
            {
                var methods = file.Items.OfType<HirImpl>().Where(impl => impl.State == state).SelectMany(impl => impl.Methods);
                if (methods.All(_checking.Read))
                {
                    yield return new Checking.Step(state, () => checker.RequireChanged(state));
                }
            }
        }

        foreach (var header in files.Where(file => file.Header))
        {
            foreach (var signature in header.Items.OfType<HirFn>().Where(_checking.Read))
            {
                yield return new Checking.Step(signature, () => checker.Recursion(signature));
                foreach (var step in Answered(signature, header.Module.Declares.Value.Name))
                {
                    yield return step;
                }
            }
        }

        yield return new Checking.Step(null, () => _program.Calls.Reach(checker.Traits, _program, resolver), Fatal: true);
        if (_checking.Stopped)
        {
            yield break;
        }

        var functions = sources.SelectMany(file => file.Items).Where(_checking.Read)
            .SelectMany(item => item is HirFn fn ? [fn] : item is HirImpl impl ? impl.Methods.Where(_checking.Read) : Array.Empty<HirFn>());
        var programMocks = sources.SelectMany(file => file.Items).OfType<HirMock>();
        var bodies = _checking.StateBodies().Concat(programMocks.SelectMany(mock => mock.Functions)).Where(_checking.Read);
        foreach (var fn in functions.Concat(_checking.StdlibMethods()).Concat(bodies))
        {
            yield return new Checking.Step(fn, () => _program.Calls.RequireRecursion(fn));
            if (_checking.Read(fn))
            {
                yield return new Checking.Step(fn, () => _program.Known.RequireInstances(fn, _program));
            }
        }

        yield return new Checking.Step(null, () => FiniteTypes.Require(_program.Records, _sink));
    }

    /// <summary>
    /// The steps that hold each provider of <paramref name="effects"/> to its effect: each operation it answers, and
    /// its mock, when it holds one.
    /// </summary>
    private IEnumerable<Checking.Step> Providers(Effects effects)
    {
        foreach (var (provider, effect, operation) in effects.Answers())
        {
            yield return new Checking.Step(null, () => effects.RequireAnswer(provider, effect, operation, _checking.Phase));
        }

        foreach (var (provider, effect, mock) in effects.Mocks())
        {
            yield return new Checking.Step(null, () => effects.RequireMock(provider, effect, mock, _checking.Phase));
        }
    }

    /// <summary>
    /// The step that holds the body <paramref name="signature"/>, a function a header of <paramref name="module"/>
    /// declares, declares to it, once neither is abandoned. A signature that declares no body was refused by the
    /// resolver, and declares its own symbol.
    /// </summary>
    private IEnumerable<Checking.Step> Answered(HirFn signature, string module)
    {
        if (!_checking.Read(signature))
        {
            yield break;
        }

        if (signature.Declares.Value is not FunctionSymbol { Function: var body })
        {
            yield break;
        }

        if (body == signature)
        {
            yield break;
        }

        if (!_checking.Read(body))
        {
            yield break;
        }

        yield return new Checking.Step(signature, () => HeaderSignatures.Require(signature, body, module, _checking.Phase, _sink));
    }

    /// <summary>
    /// A root is the start of a run of its own, which the crt starts: `main` answers the run's exit code, and a test
    /// nothing, as <see cref="EntryPoint.RequireExitCode"/> and <see cref="RequireTest"/> hold them.
    /// </summary>
    private void RequireRoot(HirFn root)
    {
        if (root.Test)
        {
            RequireTest(root);
            return;
        }

        EntryPoint.RequireExitCode(_program!, _sink, root);
    }

    /// <summary>
    /// A test is the root of a run of its own, which nothing calls and nothing passes a value to: it takes no parameter
    /// and no type parameter, and answers `Unit`; anything else is refused at its name.
    /// </summary>
    private void RequireTest(HirFn test)
    {
        var result = _program!.Read(test.Signature.Result);
        var takes = test.Signature.Generics is not null || test.Signature.Parameters.Parameters.Count > 0;
        var answersUnit = result.Refused() || result is UnitType;
        if (takes || !answersUnit)
        {
            throw Refuse.At(_sink, test.Span, test.Name, $"the test `{test.Name.Text}` is `{Spans.Text(test.Signature.Span)}`, not `() -> Unit`",
                $"A test is the root of a run of its own, which passes it nothing and takes nothing back: write `test fn {test.Name.Text}() -> Unit`.",
                ErrorCodes.TestSignature);
        }
    }
}
