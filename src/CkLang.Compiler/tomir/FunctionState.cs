using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// What the checker settled for one function instance, read in the instance's terms: tomir's one door to the checked
/// program. A type parameter reads as the type the instance pins it to.
/// </summary>
public sealed class FunctionState(CheckedProgram program, FunctionInstance instance, ErrorSink sink)
{
    /// <summary>The instance it reads the checked program in.</summary>
    public FunctionInstance Instance => instance;

    /// <summary>The declaration the instance is of, the lambda's or the function's.</summary>
    public SourceId Source => instance.Lambda is { } lambda ? lambda.Id : instance.Function.Id;

    /// <summary>The sink that marks the node the translation works on, which every node it makes is claimed at.</summary>
    public ErrorSink Sink => sink;

    /// <summary>The stdlib's Int, which a loop's counter, a list's slots and its first empty slot are.</summary>
    public IntegerType Int => program.Items.Int;

    /// <summary>The one rule by which a coercion widens a value, which the checker held it to.</summary>
    public Widening Widening => program.Widening;

    /// <summary>The stdlib's Unit, which a block that ends without a value answers.</summary>
    public UnitType Unit => program.Items.Unit;

    /// <summary>The stdlib's Bool, which a comparison answers.</summary>
    public CkType Bool => program.Items.Bool;

    /// <summary>The concrete type of <paramref name="expression"/> in this instance.</summary>
    public CkType TypeOf(HirExpression expression) => instance.Concrete(program.TypeOf(expression));

    /// <summary>
    /// The value the instance pins <paramref name="parameter"/>, a value parameter of its function, to, as 4 for `n` of
    /// `List&lt;Int, size: n&gt;` at a `List&lt;Int, size: 4&gt;`, or `EUR` for `c` of `Till&lt;currency: c&gt;` at a
    /// `Till&lt;EUR&gt;`: a read of it is that constant, a number or the variant it builds, and costs nothing at run
    /// time.
    /// </summary>
    public ValueArgument Pinned(TypeParameterSymbol parameter)
    {
        var declared = TypeResolver.TypeParameters(instance.Function);
        var index = declared.ToList().IndexOf((HirTypeParameter)parameter.Declaration);
        if (index < 0)
        {
            throw new InvalidOperationException($"compiler bug: a body reads the value parameter `{parameter.Name.Text}`, which its function does not take");
        }

        if (instance.Types[index] is not ValueArgument pinned)
        {
            throw new InvalidOperationException($"compiler bug: an instance pins the value parameter `{parameter.Name.Text}` to no value");
        }

        return pinned;
    }

    /// <summary>
    /// The value <paramref name="expression"/> is: past each `::<T>` that converts a value into its own type in this
    /// instance, or a newtype into or out of its representation, which is that value itself in the same bytes, and a
    /// name the checker read as a marked literal, `EUR23`, which is that literal.
    /// </summary>
    public HirExpression Bare(HirExpression expression)
    {
        var bare = DistinctType.Bare(expression, TypeOf);
        if (bare is HirName { Literal: { } literal })
        {
            return literal;
        }

        return bare;
    }

    /// <summary>The concrete type the local <paramref name="local"/> holds in this instance.</summary>
    public CkType StoredOf(HirNode local) => instance.Concrete(program.StoredOf(local));

    /// <summary>The concrete type the function, or the lambda, returns in this instance.</summary>
    public CkType Result => instance.Lambda is { } lambda
        ? ((FnType)TypeOf(lambda)).Result
        : instance.Concrete(program.Read(instance.Function.Signature.Result));

    /// <summary>The parameters of the function, or of the lambda, this instance is.</summary>
    public IReadOnlyList<HirLocalParameter> Declared => Of(instance);

    /// <summary>The concrete type of each parameter of <paramref name="callee"/>, in order, in that instance.</summary>
    public IReadOnlyList<CkType> Parameters(FunctionInstance callee) => [.. Of(callee).Select(parameter => callee.Concrete(program.StoredOf(parameter)))];

    /// <summary>Whether each parameter of <paramref name="callee"/>, in order, is mut, so its call lends it the place its argument names.</summary>
    public IReadOnlyList<bool> Lent(FunctionInstance callee) => [.. Of(callee).Select(parameter => parameter.IsMut)];

    private static IReadOnlyList<HirLocalParameter> Of(FunctionInstance callee) =>
        callee.Lambda?.Parameters ?? (IReadOnlyList<HirLocalParameter>)callee.Function.Signature.Parameters.Parameters;

    /// <summary>
    /// Each local of the function it is written in that the lambda <paramref name="passed"/> is an instance of reads,
    /// with its concrete type there, in the order the resolver listed them; none for an instance of a function. A
    /// parameter of type `Fn` it reads is one of them, with the instance that was passed for it. A local of type Unit
    /// is none: its one value holds no byte, so it carries nothing.
    /// </summary>
    public IReadOnlyList<Capture> Captures(FunctionInstance passed)
    {
        if (passed.Lambda is not { } lambda)
        {
            return [];
        }

        var captures = new List<Capture>();
        foreach (var local in lambda.Captures.Value.Select(symbol => Named.Local(symbol)!))
        {
            var type = passed.Concrete(program.StoredOf(local));
            if (type is UnitType)
            {
                continue;
            }

            var bound = type is FnType ? Bound(passed, (HirLocalParameter)local) : null;
            captures.Add(new Capture(local, type, bound));
        }

        return captures;
    }

    /// <summary>The record or variant <paramref name="type"/>, a concrete type, with its fields in source order.</summary>
    public CheckedRecord RecordOf(RecordType type) => program.Records.Find(type);

    /// <summary>The data type <paramref name="type"/>, a concrete type, with its variants in source order, the order of their tags.</summary>
    public CheckedData DataOf(DataType type) => program.Records.Find(type);

    /// <summary>The number of <paramref name="variant"/> among its data type's variants in source order, the tag that names it.</summary>
    public int Number(RecordType variant)
    {
        var variants = DataOf(variant.Union!).Variants;
        var number = variants.TakeWhile(known => known.Type != variant).Count();
        if (number == variants.Count)
        {
            throw new InvalidOperationException($"compiler bug: the checker let through `{variant}`, a variant of no data type");
        }

        return number;
    }

    /// <summary>The variant <paramref name="pattern"/> names, as it is in this instance, or null.</summary>
    public CheckedRecord? Variant(HirPattern pattern) => Record(program.Read(pattern.Variant));

    /// <summary>The side of a union <paramref name="pattern"/> names by its type, as it is in this instance, or null.</summary>
    public CkType? Side(HirPattern pattern)
    {
        if (program.Read(pattern.Side) is not { } side)
        {
            return null;
        }

        return instance.Concrete(side);
    }

    /// <summary>The variant the field read <paramref name="field"/> reaches through, as it is in this instance, or null.</summary>
    public CheckedRecord? Through(HirField field) => Record(program.Read(field.Through));

    /// <summary>
    /// The variant <paramref name="expression"/> builds, as it is in this instance, or null: a read of a value parameter
    /// of an enumeration builds the variant the instance pins it to.
    /// </summary>
    public CheckedRecord? Built(HirExpression expression)
    {
        if (expression is HirName { Symbol.Value: TypeParameterSymbol parameter } && Pinned(parameter).Variant is { } variant)
        {
            return program.Records.Find(variant);
        }

        return Record(program.Known.Built(expression));
    }

    /// <summary>
    /// The leaf the operator application <paramref name="apply"/> reaches, at its concrete types in this instance; null
    /// when it calls an impl method, the site it is.
    /// </summary>
    public ResolvedOperator? Operator(HirApply apply) =>
        program.Read(apply.Resolved) is { } resolved ? resolved with { At = instance.Concrete(resolved.At), Result = instance.Concrete(resolved.Result) } : null;

    /// <summary>The arms of <paramref name="match"/> that are code in this instance, by the one dead-branch rule.</summary>
    public IReadOnlyList<HirMatchArm> Arms(HirMatch match) => program.Known.Arms(match, instance.Concrete);

    /// <summary>The branch of <paramref name="choice"/> that is code in this instance, by the one dead-branch rule; null when both are.</summary>
    public KnownValues.Choice? Choose(HirIf choice) => program.Known.Choose(choice, instance.Concrete);

    /// <summary>Whether <paramref name="test"/> holds in this instance, or null where only the running program knows.</summary>
    public bool? Decides(HirTypeTest test) => program.Known.Decides(test, TypeOf(test.Subject));

    /// <summary>The value the literal of <paramref name="pattern"/> matches: its integer, or the integer its truth is.</summary>
    public Int128 Matched(HirLiteralPattern pattern) => program.Known.Matched(pattern);

    /// <summary>The bytes the checker decoded from the string literal <paramref name="text"/>.</summary>
    public byte[] Bytes(HirString text) => program.Read(text.Bytes)!;

    /// <summary>
    /// The value the static object of <paramref name="field"/>'s state lays out for it, as the checker built it.
    /// </summary>
    public HirExpression Built(HirStateField field) => program.Read(field.Built)!;

    /// <summary>The N of `while&lt;N&gt;` in this instance.</summary>
    public Int128 Most(HirWhile head) => Counted(program.Read(head.Most)!);

    /// <summary>The N of `for i in N` in this instance; null for a `for` over a list.</summary>
    public Int128? Most(HirOver head)
    {
        if (program.Read(head.Most) is not { } most)
        {
            return null;
        }

        return Counted(most);
    }

    /// <summary>
    /// The number <paramref name="most"/>, the bound the checker read, is in this instance, which pins a value
    /// parameter.
    /// </summary>
    private Int128 Counted(CkType most)
    {
        if (instance.Concrete(most) is not ValueArgument { Number: { } number })
        {
            throw new InvalidOperationException($"compiler bug: an instance pins the loop bound `{most}` to no number");
        }

        return number;
    }

    /// <summary>Whether a call lends <paramref name="let"/> to a mut parameter, so it lies in bytes of its own, a scalar too.</summary>
    public bool Lent(HirLet let) => program.Read(let.Lent);

    /// <summary>The leaf of every list <paramref name="call"/> is, as `xs.len()` is in place, or null for any other call.</summary>
    public ListCall? Listed(HirCall call) => program.Read(call.OfList);

    /// <summary>The leaf of the kernel <paramref name="call"/> makes, as `Floor::leaf(d, into, count)` does, or null for any other call.</summary>
    public KernelCall? Kernel(HirCall call) => program.Read(call.Kernel);

    /// <summary>The sides of the value coming down that <paramref name="step"/> of a pipe takes, as they are in this instance.</summary>
    public CkType Takes(HirPipeStep step) => instance.Concrete(program.Read(step.Takes));

    /// <summary>Whether <paramref name="call"/> lends a place to a mut parameter, which the checker found.</summary>
    public bool Lends(HirCalling call) => program.Read(call.Lends);

    /// <summary>
    /// The leaf the call <paramref name="call"/> reaches, at its concrete types in this instance: of `Floor::leaf(…)`, of
    /// a stdlib function whose body is one, or of a provider's such function a stdlib call of an operation is wired to in
    /// this program; null for any other call.
    /// </summary>
    public ResolvedOperator? Floor(HirCall call)
    {
        if ((program.Read(call.Floor) ?? program.Calls.Leaf(call)) is not { } resolved)
        {
            return null;
        }

        return resolved with { At = instance.Concrete(resolved.At), Result = instance.Concrete(resolved.Result) };
    }

    /// <summary>What the call <paramref name="call"/> of `T::checked(e)` answers; null for any other call.</summary>
    public CheckedArithmetic? Checked(HirCall call) => program.Read(call.Checked);

    /// <summary>Whether the call <paramref name="call"/> is one of `T::wrap(e)` or `T::clamp(e)`, whose value is e's.</summary>
    public bool Cuts(HirCall call) => program.Read(call.Cuts);

    /// <summary>Whether <paramref name="index"/> reads its slot and answers an Option, rather than naming the slot a write writes.</summary>
    public bool Reads(HirIndex index) => program.Read(index.Reads);

    /// <summary>
    /// The N of the `rec&lt;N&gt;` of the function <paramref name="callee"/> is an instance of, which the checker knows; null
    /// for an instance that does not recurse, which a call enters as plainly as any other, and for a lambda's instance.
    /// </summary>
    public long? Levels(FunctionInstance callee)
    {
        if (callee.Lambda is not null)
        {
            return null;
        }

        if (!program.Calls.Recurses(callee))
        {
            return null;
        }

        return program.Read(callee.Function.Levels) is { } levels ? (long)levels : null;
    }

    /// <summary>
    /// Whether <paramref name="callee"/> stacks frames of its own, which the checker decided: it lies on a cycle with
    /// other instances, or a call of itself is a plain call.
    /// </summary>
    public bool Stacks(FunctionInstance callee) => Levels(callee) is not null && program.Calls.Stacks(callee);

    /// <summary>The functions of the call cycle the function <paramref name="callee"/> is an instance of lies on, in source order, itself among them.</summary>
    public IReadOnlyList<HirFn> Cycle(FunctionInstance callee) => program.Calls.Cycle(callee.Function);

    /// <summary>
    /// The functions of the call cycle whose levels <paramref name="passed"/> counts though it declares no bound: of a
    /// lambda that calls an instance of the cycle its holder's instance lies on, that cycle, whose level it runs; null
    /// for any other lambda and for an instance of a function.
    /// </summary>
    public IReadOnlyList<HirFn>? Reentered(FunctionInstance passed)
    {
        if (passed.Lambda is not { } lambda)
        {
            return null;
        }

        if (!program.Calls.Reenters(lambda, passed))
        {
            return null;
        }

        return Cycle(passed);
    }

    /// <summary>
    /// Whether <paramref name="instance"/> counts the levels of <paramref name="cycle"/> under its own `rec&lt;N&gt;`:
    /// it declares a bound and lies on the cycle.
    /// </summary>
    public bool CountsOwn(FunctionInstance instance, IReadOnlyList<HirFn> cycle) => Levels(instance) is not null && cycle.Contains(instance.Function);

    /// <summary>
    /// The call cycles whose counts of levels <paramref name="passed"/> takes from its caller, each cycle's functions
    /// in its order: the cycle a lambda reenters, then each cycle an instance passed to it for a parameter of type `Fn`
    /// takes, so a function between a counted frame and the lambda's call passes on the counts of the chain it runs in.
    /// A function never takes the counts of a cycle it <see cref="CountsOwn"/>.
    /// </summary>
    public IReadOnlyList<IReadOnlyList<HirFn>> Taken(FunctionInstance passed)
    {
        var taken = new List<IReadOnlyList<HirFn>>();
        if (Reentered(passed) is { } reentered)
        {
            taken.Add(reentered);
        }

        foreach (var bound in passed.Passed.OfType<FunctionInstance>())
        {
            foreach (var cycle in Taken(bound))
            {
                if (CountsOwn(passed, cycle))
                {
                    continue;
                }

                if (taken.Any(each => each[0] == cycle[0]))
                {
                    continue;
                }

                taken.Add(cycle);
            }
        }

        return taken;
    }

    /// <summary>
    /// Whether <paramref name="call"/>, a self-call, runs in place: the checker replaced it in place, and it runs this
    /// very instance. A self-call that passes another function for a parameter of type `Fn` runs another instance, in a
    /// frame of its own.
    /// </summary>
    public bool InPlace(HirCall call)
    {
        if (!program.Calls.InPlace(call))
        {
            return false;
        }

        if (Site(call) is not { } site)
        {
            throw new InvalidOperationException("compiler bug: the checker replaced a call in place that is no call site");
        }

        return Callee(site).Identity.Equals(instance);
    }

    /// <summary>The site the checker resolved for <paramref name="call"/> in this instance, or null where it read none.</summary>
    public CallSite? Site(HirCalling call) => program.Calls.Site(call, instance.Types);

    /// <summary>The instance <paramref name="site"/> reaches from this instance, which the checker answers.</summary>
    public FunctionInstance Callee(CallSite site) => program.Calls.Callee(site, instance);

    /// <summary>The instance of a type's `widen` that <paramref name="widener"/> names, which a conversion in this instance calls.</summary>
    public FunctionInstance Widened(Widener widener) => program.Calls.Widened(widener, instance);

    /// <summary>
    /// The door <paramref name="literal"/> goes through in this instance, each of its types as it is here, or null for a
    /// literal that takes its type as it is.
    /// </summary>
    public Door? Door(HirDoorLiteral literal)
    {
        if (program.Read(literal.Door) is not { } door)
        {
            return null;
        }

        IReadOnlyList<CkType> types = [.. door.Types.Select(instance.Concrete)];
        var answers = instance.Concrete(door.Answers);
        var side = instance.Concrete(door.Side);
        return door with { Types = types, Answers = answers, Side = side };
    }

    /// <summary>The instance of the `from` of <paramref name="door"/> that a literal in this instance goes through.</summary>
    public FunctionInstance Opened(Door door) => program.Calls.Opened(door, instance);

    /// <summary>What <paramref name="argument"/> passes to a parameter of type `Fn`, which the checker resolved, or null for any other value.</summary>
    public Passing? Passes(HirExpression argument) => program.Read(argument.Passes);

    /// <summary>The parameter of type `Fn` that <paramref name="call"/> calls, which the checker resolved, or null for any other call.</summary>
    public HirLocalParameter? Applied(HirCall call) => program.Calls.Deferred(call)?.Applied;

    /// <summary>
    /// The instance <paramref name="call"/>, a call to <paramref name="applied"/>, a parameter of type `Fn`, runs: what
    /// this instance was passed for the parameter, called with what the call passes for each of its own parameters of
    /// type `Fn`.
    /// </summary>
    public FunctionInstance Applying(HirCall call, HirLocalParameter applied) => WithBody(program.Calls.Applied(call, applied, instance), applied);

    /// <summary>The instance this instance was passed for <paramref name="parameter"/>, of type `Fn`, its own or one it reads.</summary>
    public FunctionInstance Bound(HirLocalParameter parameter) => Bound(instance, parameter);

    /// <summary>
    /// The instance <paramref name="holder"/> was passed for <paramref name="parameter"/>, one of type `Fn` that it calls,
    /// passes on or, as a lambda, reads: the call graph pins one to each, and a function passed by its name has a body.
    /// </summary>
    private static FunctionInstance Bound(FunctionInstance holder, HirLocalParameter parameter) => WithBody(holder.Bound(parameter), parameter);

    /// <summary><paramref name="bound"/>, which the call graph pinned to <paramref name="parameter"/>: a lambda, or a function with a body.</summary>
    private static FunctionInstance WithBody(FunctionInstance? bound, HirLocalParameter parameter) =>
        bound is not null && bound is not { Lambda: null, Function.Body: null }
            ? bound
            : throw new InvalidOperationException($"compiler bug: `{parameter.Name.Text}` was passed no function with a body");

    /// <summary>The instance what <paramref name="argument"/> passes calls, read in this instance, which the checker answers; null for any other value.</summary>
    public FunctionInstance? Passed(HirExpression argument) => program.Calls.Passed(argument, instance);

    /// <summary>The binding the local <paramref name="name"/> refers to, which the checker resolved, or the field of a state it names.</summary>
    public HirNode Binding(HirName name)
    {
        var declaring = Named.Declaring(Named.Of(name, program.Phase));
        if (declaring is null)
        {
            throw new InvalidOperationException($"compiler bug: `{name.Name.Text}` names no local and no field of a state");
        }

        return declaring;
    }

    /// <summary>The field of a mock's state <paramref name="read"/>, a test's read, names, which the resolver wrote.</summary>
    public HirStateField Field(HirMockMember read) =>
        Named.StateField(read.Symbol.Value) ?? throw new InvalidOperationException($"compiler bug: `{read.Module.Text}::mock.{read.Member.Text}` names no field of a mock");

    /// <summary>
    /// The local a write of <paramref name="name"/> writes, which the checker resolved: its binding, or, for the element a
    /// `mut for` walks or the slot a `mut match` binds, the local the list it lies in is rooted in, or the field of a
    /// state it names. Null for a name of no local and no field.
    /// </summary>
    public HirNode? Written(HirName name)
    {
        var declaring = Named.Declaring(Named.Of(name, program.Phase));
        if (declaring is IHirElement element && program.Read(element.LiesIn) is { } list)
        {
            return Binding(list);
        }

        return declaring;
    }

    /// <summary>The local <paramref name="write"/> writes, which the checker resolved.</summary>
    public HirNode Written(HirWriting write) => Binding(program.Read(write.Root));

    /// <summary>
    /// The record or variant <paramref name="declared"/>, which the checker named in the function, as it is here: a
    /// variant of `Option&lt;T&gt;` the variant of the instance of `Option` it is at; null for null.
    /// </summary>
    private CheckedRecord? Record(CheckedRecord? declared) =>
        declared is null ? null : program.Records.Find((RecordType)instance.Concrete(declared.Type));
}
