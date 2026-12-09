using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The check pass over one compile's HIR, its phase begun and sealed by its program, as a sequence of steps the driver
/// runs one at a time: the items a program may declare, the stdlib's types, the stdlib's `Int` and `Bool`, the types of
/// the stdlib and then those of the program, as <see cref="Types"/> says, each provider's answers and its mock's, each
/// constant, unless a size checked it first, the config file's value, each field of a mock's state or an actor's, each
/// body, the recursion bound of each signature a header declares and that signature against the body it declares, the
/// call graph once every body is read, the words each instance's call takes, each function's recursion bound, and that
/// no type holds itself, once every instance of a generic record or data type is made. A step that refuses reports the
/// refusal into the sink and stops there with a <see cref="ReportedRefusal"/>; the pass abandons the tree the step
/// reads, whose later steps never run, and goes on with the next step, so it reports every refusal. A step whose
/// refusal leaves nothing to read after it ends the pass.
/// The stdlib's bodies are read by their shape alone, a Floor leaf call or an operator's `if`, so the pass abandons them
/// unread, but its functions with a body and its mock's, which a call reaches as it reaches a program's.
/// </summary>
public sealed class Checking
{
    private readonly HirProgram _hir;
    private readonly HirPhase _phase;
    private readonly HirFile _types;

    /// <summary>How the program was lexed, by which a claim of `Literal` names only a marker a literal is written with.</summary>
    private readonly LexerRules _rules;
    private readonly string _configName;
    private readonly IReadOnlyList<HirFn> _roots;
    private readonly ErrorSink _sink;
    private readonly HashSet<HirNode> _abandoned = new(ReferenceEqualityComparer.Instance);
    private CheckedProgram? _program;
    private bool _stopped;

    private Checking(HirProgram hir, HirFile types, LexerRules rules, string configName, IReadOnlyList<HirFn> roots, ErrorSink sink)
    {
        _hir = hir;
        _types = types;
        _rules = rules;
        _configName = configName;
        _roots = roots;
        _sink = sink;
        _phase = hir.Begin(HirPass.Check);
    }

    /// <summary>
    /// The check pass over <paramref name="hir"/>, lexed by <paramref name="rules"/>, whose stdlib's unit <paramref name="types"/> declares the types
    /// every program needs, whose effects <paramref name="configName"/> chooses the providers of, and whose runs start
    /// at <paramref name="roots"/>, `main` and every test, every refusal reported into <paramref name="sink"/>.
    /// </summary>
    public static Checking Begin(HirProgram hir, HirFile types, LexerRules rules, string configName, IReadOnlyList<HirFn> roots, ErrorSink sink) =>
        new(hir, types, rules, configName, roots, sink);

    /// <summary>One step of the pass: what it runs, and the tree it reads, which its refusal abandons; a fatal step's refusal ends the pass.</summary>
    public sealed record Step(HirNode? Tree, Action Run, bool Fatal = false);

    /// <summary>Each step, made as the steps before it ran, so a step reads what they settled.</summary>
    public IEnumerable<Step> Steps()
    {
        var files = _hir.Files;
        var sources = _hir.Sources;
        var units = _hir.Stdlib.Concat(files).ToList();
        foreach (var file in files)
        {
            foreach (var item in file.Items)
            {
                yield return new Step(item, () => ProgramItems.Require(item, file.Header, _sink));
            }
        }

        var chosen = _hir.Config?.Providers ?? new Dictionary<string, string>();
        var effects = new Effects([.. _hir.Stdlib, .. sources], _hir.Providers, _configName, chosen, _sink);

        StdlibTypes? stdlib = null;
        yield return new Step(null, () => stdlib = StdlibTypes.Of(_hir.Stdlib, _sink), Fatal: true);
        if (_stopped)
        {
            yield break;
        }

        var items = units.SelectMany(unit => unit.Items).ToList();
        var reads = new ConstantReads(items.OfType<HirConst>());
        var constants = new Constants(reads, _sink);
        var widen = LanguageItems.Trait(_hir.Stdlib, LanguageNames.Widen);
        var literal = LanguageItems.Trait(_hir.Stdlib, LanguageNames.Literal);
        var roster = new TraitRoster(_phase, files.Select(file => file.Span.File).ToHashSet(), widen, literal, _rules, _sink);
        var resolver = new TypeResolver(stdlib!, _phase, constants, roster, _sink);
        var set = new RecordSet([.. items.OfType<HirValueType>().Where(type => type.Head.Generics is not null)], resolver);
        yield return new Step(null, () =>
        {
            var items = LanguageItems.Of(resolver, _types, _sink);
            _program = new CheckedProgram(_hir, _phase, set, roster, new Widening(set, roster, widen, _phase), literal, items, _sink);
        }, Fatal: true);
        if (_stopped)
        {
            yield break;
        }

        var traits = items.OfType<HirTrait>().ToList();
        var checker = new TypeChecker(_program!, resolver, effects, traits, _sink);
        constants.Begin(checker, _program!, resolver);
        foreach (var step in Types(_hir.Stdlib, resolver, roster, program: false).Concat(Types(files, resolver, roster, program: true)))
        {
            yield return step;
        }

        foreach (var root in _roots.Where(Read))
        {
            yield return new Step(root, () => RequireRoot(root));
        }

        foreach (var (provider, effect, operation) in effects.Answers())
        {
            yield return new Step(null, () => effects.RequireAnswer(provider, effect, operation, _phase));
        }

        foreach (var (provider, effect, mock) in effects.Mocks())
        {
            yield return new Step(null, () => effects.RequireMock(provider, effect, mock, _phase));
        }

        foreach (var constant in items.OfType<HirConst>().Where(Read))
        {
            yield return new Step(constant, () => constants.Check(constant));
        }

        var stdlibMethods = _hir.Stdlib.SelectMany(unit => unit.Items).OfType<HirImpl>().Where(Read)
            .SelectMany(impl => impl.Methods.Where(Read)).ToList();
        foreach (var method in stdlibMethods)
        {
            yield return new Step(method, () => checker.Fn(method));
        }

        if (_hir.Config is { } config && Read(config))
        {
            yield return new Step(config, () => checker.Config(config));
        }

        var mocks = _hir.Stdlib.Concat(sources).SelectMany(unit => unit.Items).OfType<HirMock>().ToList();
        var states = sources.SelectMany(file => file.Items).OfType<HirState>();
        foreach (var field in mocks.Select(mock => mock.State).Concat(states).SelectMany(state => state.Fields).Where(Read))
        {
            yield return new Step(field, () => checker.StateField(field));
        }

        var stateBodies = StateBodies(mocks).Where(Read).ToList();
        foreach (var body in stateBodies)
        {
            yield return new Step(body, () => checker.Fn(body));
        }

        foreach (var mock in mocks.Where(mock => mock.Functions.All(Read)))
        {
            yield return new Step(mock, () => checker.RequireChanged(mock.State));
        }

        foreach (var item in sources.SelectMany(file => file.Items).Where(Read))
        {
            if (item is HirFn fn)
            {
                yield return new Step(fn, () => checker.Fn(fn));
            }
            else if (item is HirImpl impl)
            {
                foreach (var method in impl.Methods.Where(Read))
                {
                    yield return new Step(method, () => checker.Fn(method));
                }
            }
        }

        foreach (var file in sources)
        {
            foreach (var state in file.Items.OfType<HirState>())
            {
                var methods = file.Items.OfType<HirImpl>().Where(impl => impl.State == state).SelectMany(impl => impl.Methods);
                if (methods.All(Read))
                {
                    yield return new Step(state, () => checker.RequireChanged(state));
                }
            }
        }

        foreach (var header in files.Where(file => file.Header))
        {
            foreach (var signature in header.Items.OfType<HirFn>().Where(Read))
            {
                yield return new Step(signature, () => checker.Recursion(signature));
                foreach (var step in Answered(signature, header.Module.Declares.Value.Name))
                {
                    yield return step;
                }
            }
        }

        yield return new Step(null, () => _program!.Calls.Reach(checker.Traits, _program, resolver), Fatal: true);
        if (_stopped)
        {
            yield break;
        }

        var functions = sources.SelectMany(file => file.Items).Where(Read)
            .SelectMany(item => item is HirFn fn ? [fn] : item is HirImpl impl ? impl.Methods.Where(Read) : Array.Empty<HirFn>());
        foreach (var fn in functions.Concat(stdlibMethods).Concat(stateBodies))
        {
            yield return new Step(fn, () => _program!.Calls.RequireRecursion(fn));
            if (Read(fn))
            {
                yield return new Step(fn, () => _program!.Known.RequireInstances(fn, _program!));
            }
        }

        yield return new Step(null, () => FiniteTypes.Require(_program!.Records, _sink));
    }

    /// <summary>
    /// The functions whose bodies follow the fields of every mock of <paramref name="mocks"/>, the stdlib's and the
    /// program's, because they read and write a mock's state: each free function of the stdlib with a body, a provider's
    /// among them, and each function of a mock. A call reaches each as it reaches a program's function.
    /// </summary>
    private IEnumerable<HirFn> StateBodies(IReadOnlyList<HirMock> mocks)
    {
        var free = _hir.Stdlib.SelectMany(unit => unit.Items).OfType<HirFn>().Where(fn => fn.Body is not null);
        return free.Concat(mocks.SelectMany(mock => mock.Functions));
    }

    /// <summary>
    /// The step that holds the body <paramref name="signature"/>, a function a header of <paramref name="module"/>
    /// declares, declares to it, once neither is abandoned. A signature that declares no body was refused by the
    /// resolver, and declares its own symbol.
    /// </summary>
    private IEnumerable<Step> Answered(HirFn signature, string module)
    {
        if (!Read(signature))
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

        if (!Read(body))
        {
            yield break;
        }

        yield return new Step(signature, () => HeaderSignatures.Require(signature, body, module, _phase, _sink));
    }

    /// <summary>
    /// The steps that settle the types of <paramref name="units"/>, the stdlib's or the program's: every record and data
    /// type where it is declared, before any type names it, the type each alias and newtype of the program names, the
    /// type of each field of every trait, the type parameters of every impl, then the type arguments it gives its trait
    /// and the value it fixes for each field of it, the key of every impl whose type arguments were read, so a signature
    /// sets a field of a trait through it, the signature of each method of every trait and impl and of each program
    /// function, then each impl refused there left out, each other one's instance of its trait and the impl held to its
    /// trait, and then each field of a
    /// trait a signature reads of a type that holds no type parameter, against those impls. The stdlib's are
    /// settled before the program's, so a constant a size of the program names is checked with every operator of the
    /// stdlib at hand. Each default a declaration's head gives is held to its parameter's kind once its fields are read.
    /// </summary>
    private IEnumerable<Step> Types(IReadOnlyList<HirFile> units, TypeResolver resolver, TraitRoster roster, bool program)
    {
        var items = units.SelectMany(unit => unit.Items).ToList();
        foreach (var type in items.OfType<HirValueType>().Where(Read))
        {
            yield return new Step(type, () => resolver.Declare(type));
        }

        if (program)
        {
            foreach (var declared in items.Where(item => item is HirAlias or HirDistinct && Read(item)))
            {
                yield return new Step(declared, () => resolver.Declared(declared));
            }
        }

        foreach (var trait in items.OfType<HirTrait>().Where(Read))
        {
            yield return new Step(trait, () => resolver.Fields(trait));
        }

        foreach (var item in items.Where(Read))
        {
            if (Head(item) is { } head)
            {
                yield return new Step(head, () => resolver.Defaults(head));
            }
        }

        foreach (var impl in items.OfType<HirImpl>().Where(Read))
        {
            yield return new Step(impl, () => resolver.Within(impl));
        }

        foreach (var impl in items.OfType<HirImpl>().Where(Read))
        {
            yield return new Step(impl.Trait, () => ImplSignatures.Head(impl, resolver, _phase, _sink));
        }

        foreach (var impl in items.OfType<HirImpl>().Where(impl => Read(impl) && Read(impl.Trait)))
        {
            yield return new Step(impl.Trait, () => roster.Add(impl));
        }

        var signed = units.SelectMany(unit => unit.Items.Where(Read).SelectMany(item => Signed(item, program))).ToList();
        foreach (var fn in signed)
        {
            yield return new Step(fn, () => FunctionDeclarations.Signature(fn, resolver, _phase, _sink));
        }

        yield return new Step(null, roster.LeaveClashed);
        foreach (var impl in items.OfType<HirImpl>().Where(impl => Read(impl) && Read(impl.Trait)))
        {
            yield return new Step(impl.Trait, () => ImplSignatures.Instantiate(impl, resolver, _phase));
        }

        foreach (var impl in items.OfType<HirImpl>().Where(impl => Read(impl) && Read(impl.Trait)))
        {
            yield return new Step(impl.Trait, () => roster.Hold(impl, resolver));
        }

        foreach (var fn in signed.Where(Read))
        {
            yield return new Step(fn, () => FunctionDeclarations.Implemented(fn, roster, _phase, _sink));
        }
    }

    /// <summary>The head of <paramref name="item"/> when it declares a type or a trait, whose parameters may give defaults; null for any other item.</summary>
    private static HirTypeHead<HirTypeParameter>? Head(HirItem item) => item switch
    {
        HirValueType type => type.Head,
        HirAlias alias => alias.Head,
        HirDistinct distinct => distinct.Head,
        HirNewtype newtype => newtype.Head,
        HirTrait trait => trait.Head,
        _ => null,
    };

    /// <summary>
    /// The functions of <paramref name="item"/> whose signature a step writes: each method of a trait or an impl, each
    /// operation of an effect, and each function of a mock. Every function a file declares is signed except a Floor leaf,
    /// which is a stdlib function without a body: its types are read where it is applied.
    /// </summary>
    private static IEnumerable<HirFn> Signed(HirItem item, bool program)
    {
        if (item is HirTrait trait)
        {
            return trait.Methods;
        }

        if (item is HirImpl impl)
        {
            return impl.Methods;
        }

        if (item is HirEffect effect)
        {
            return effect.Operations;
        }

        if (item is HirFn fn && (program || fn.Body is not null))
        {
            return [fn];
        }

        if (item is HirMock mock)
        {
            return mock.Functions;
        }

        return [];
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

    /// <summary>Whether no step abandoned <paramref name="tree"/>, so a later step may read it.</summary>
    private bool Read(HirNode tree) => !_abandoned.Contains(tree);

    /// <summary>
    /// Abandons what <paramref name="step"/> read, which it refused: every slot of the pass in its tree that it left
    /// unwritten takes the value a refused tree holds, and no later step reads the tree. A fatal step ends the pass.
    /// </summary>
    public void Refused(Step step)
    {
        if (step.Fatal)
        {
            _stopped = true;
        }

        if (step.Tree is { } tree)
        {
            _abandoned.Add(tree);
            tree.Abandon(_phase);
            if (tree is HirFn fn)
            {
                _program?.Calls.Forget(fn);
            }
        }
    }

    /// <summary>
    /// Ends the pass: the stdlib's bodies, read by their shape alone, and every tree when a fatal step refused, are
    /// abandoned, and the program seals every slot of the pass. Answers what the pass settled, or null when a fatal step
    /// refused.
    /// </summary>
    public CheckedProgram? End()
    {
        _hir.Seal(_phase, abandoned: _stopped ? _hir.Roots : _hir.Stdlib);
        return _stopped ? null : _program;
    }
}
