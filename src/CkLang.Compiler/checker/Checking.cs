using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The check pass over one program's HIR, its phase begun and sealed by the program: what the stdlib's check,
/// <see cref="StdlibCheck"/>, and each project's, <see cref="ProjectCheck"/>, share. Each check is a sequence of steps
/// the driver runs one at a time. A step that refuses reports the refusal into the sink and stops there with a
/// <see cref="ReportedRefusal"/>; the pass abandons the tree the step reads, whose later steps never run, and goes on
/// with the next step, so it reports every refusal. A step whose refusal leaves nothing to read after it ends the pass.
/// The stdlib's bodies are read by their shape alone, a Floor leaf call or an operator's `if`, so the pass abandons
/// them unread, but its functions with a body and its mock's, which a call reaches as it reaches a program's.
/// </summary>
public sealed class Checking
{
    private readonly HirProgram _hir;
    private readonly ErrorSink _sink;
    private readonly HashSet<HirNode> _abandoned = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// The pass over <paramref name="hir"/>, its phase begun now, every refusal reported into <paramref name="sink"/>;
    /// no step of it reads a tree of <paramref name="refused"/>, which the stdlib's check refused.
    /// </summary>
    public Checking(HirProgram hir, ErrorSink sink, IEnumerable<HirNode> refused)
    {
        _hir = hir;
        _sink = sink;
        _abandoned.UnionWith(refused);
        Phase = hir.Begin(HirPass.Check);
    }

    /// <summary>One step of the pass: what it runs, and the tree it reads, which its refusal abandons; a fatal step's refusal ends the pass.</summary>
    public sealed record Step(HirNode? Tree, Action Run, bool Fatal = false);

    /// <summary>The phase of the pass, which writes its slots.</summary>
    public HirPhase Phase { get; }

    /// <summary>Whether a fatal step refused, which ends the pass.</summary>
    public bool Stopped { get; private set; }

    /// <summary>Each tree a step refused, the stdlib's among a project's.</summary>
    public IReadOnlySet<HirNode> Abandoned => _abandoned;

    /// <summary>The call graph a function a step refused is taken out of, once the check made it.</summary>
    public CallGraph? Calls { get; set; }

    /// <summary>
    /// Ends the pass once every step ran: the stdlib's bodies it holds, read by their shape alone, and every tree when a
    /// fatal step refused, are abandoned, and the program seals every slot of the pass over the trees it holds.
    /// </summary>
    public void End()
    {
        IReadOnlyList<HirNode> abandoned = _hir.Units;
        if (Stopped)
        {
            abandoned = _hir.Roots;
        }

        _hir.Seal(Phase, abandoned);
    }

    /// <summary>Whether the pass ended and no fatal step refused, so what it settled is read.</summary>
    public bool Settled => Phase.Sealed && !Stopped;

    /// <summary>
    /// Abandons what <paramref name="step"/> read, which it refused: every slot of the pass in its tree that it left
    /// unwritten takes the value a refused tree holds, and no later step reads the tree. A fatal step ends the pass.
    /// </summary>
    public void Refused(Step step)
    {
        if (step.Fatal)
        {
            Stopped = true;
        }

        if (step.Tree is { } tree)
        {
            _abandoned.Add(tree);
            tree.Abandon(Phase);
            if (tree is HirFn fn)
            {
                Calls?.Forget(fn);
            }
        }
    }

    /// <summary>Whether no step abandoned <paramref name="tree"/>, so a later step may read it.</summary>
    public bool Read(HirNode tree) => !_abandoned.Contains(tree);

    /// <summary>Each method of each impl of the stdlib that no step abandoned.</summary>
    public IEnumerable<HirFn> StdlibMethods() =>
        _hir.Stdlib.SelectMany(unit => unit.Items).OfType<HirImpl>().Where(Read).SelectMany(impl => impl.Methods.Where(Read));

    /// <summary>
    /// The functions of the stdlib whose bodies follow the fields of every mock, because they read and write a mock's
    /// state: each free function of the stdlib with a body, a provider's among them, and each function of a stdlib
    /// mock. A call reaches each as it reaches a program's function.
    /// </summary>
    public IEnumerable<HirFn> StateBodies()
    {
        var items = _hir.Stdlib.SelectMany(unit => unit.Items).ToList();
        var free = items.OfType<HirFn>().Where(fn => fn.Body is not null);
        return free.Concat(items.OfType<HirMock>().SelectMany(mock => mock.Functions));
    }

    /// <summary>
    /// The steps that settle the types of <paramref name="units"/>, the stdlib's or the program's: every record and
    /// data type where it is declared, before any type names it, the type each alias and newtype of the program names,
    /// the type of each field of every trait, the type parameters of every impl, then the type arguments it gives its
    /// trait and the value it fixes for each field of it, the key of every impl whose type arguments were read, so a
    /// signature sets a field of a trait through it, each trait a newtype derives held to those keys, the signature of
    /// each method of every trait and impl and of each program function, then each impl refused there left out, each
    /// other one's instance of its trait and the impl held to its trait, and then each field of a trait a signature
    /// reads of a type that holds no type parameter, against those impls. The stdlib's are settled before the
    /// program's, so a constant a size of the program names is checked with every operator of the stdlib at hand. Each
    /// default a declaration's head gives is held to its parameter's kind once its fields are read.
    /// </summary>
    public IEnumerable<Step> Types(IReadOnlyList<HirFile> units, TypeResolver resolver, TraitRoster roster, bool program)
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
            yield return new Step(impl.Trait, () => ImplSignatures.Head(impl, resolver, Phase, _sink));
        }

        foreach (var impl in items.OfType<HirImpl>().Where(impl => Read(impl) && Read(impl.Trait)))
        {
            yield return new Step(impl.Trait, () => roster.Add(impl));
        }

        foreach (var distinct in items.OfType<HirDistinct>().Where(Read))
        {
            foreach (var derived in distinct.Derived)
            {
                yield return new Step(derived, () => roster.Derive(distinct, derived, resolver.Standing(distinct)));
            }
        }

        var signed = units.SelectMany(unit => unit.Items.Where(Read).SelectMany(Signed)).ToList();
        foreach (var fn in signed)
        {
            yield return new Step(fn, () => FunctionDeclarations.Signature(fn, resolver, Phase, _sink));
        }

        yield return new Step(null, roster.LeaveClashed);
        foreach (var impl in items.OfType<HirImpl>().Where(impl => Read(impl) && Read(impl.Trait)))
        {
            yield return new Step(impl.Trait, () => ImplSignatures.Instantiate(impl, resolver, Phase));
        }

        foreach (var impl in items.OfType<HirImpl>().Where(impl => Read(impl) && Read(impl.Trait)))
        {
            yield return new Step(impl.Trait, () => roster.Hold(impl, resolver));
        }

        foreach (var fn in signed.Where(Read))
        {
            yield return new Step(fn, () => FunctionDeclarations.Implemented(fn, roster, Phase, _sink));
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
    /// operation of an effect, and each function of a mock. Every function a file declares is signed, a Floor leaf too,
    /// whose parameters' types bind what a call of it pins.
    /// </summary>
    private static IEnumerable<HirFn> Signed(HirItem item)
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

        if (item is HirFn fn)
        {
            return [fn];
        }

        if (item is HirMock mock)
        {
            return mock.Functions;
        }

        return [];
    }

}
