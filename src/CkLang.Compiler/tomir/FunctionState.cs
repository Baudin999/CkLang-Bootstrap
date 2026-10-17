using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Where the translation of one function instance stands: the program it reads, the instance, the translation of its
/// body, the function it builds, and the local each binding of the HIR took.
/// </summary>
public sealed class FunctionState(CheckedProgram program, FunctionInstance instance, Layouts layouts, IBodyTranslation body)
{
    private readonly Dictionary<HirNode, MirLocal> _locals = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirNode, MirLocation> _stored = new(ReferenceEqualityComparer.Instance);

    public Layouts Layouts => layouts;

    /// <summary>The stdlib's Int, which a loop's counter and a list's live length are.</summary>
    public IntegerType Int => program.Int;

    /// <summary>The stdlib's Bool, which a comparison answers.</summary>
    public CkType Bool => program.Bool;

    /// <summary>The concrete type of <paramref name="expression"/> in this instance.</summary>
    public CkType TypeOf(HirExpression expression) => instance.Concrete(program.TypeOf(expression));

    /// <summary>The concrete type the local <paramref name="local"/> holds in this instance.</summary>
    public CkType StoredOf(HirNode local) => instance.Concrete(program.StoredOf(local));

    /// <summary>The concrete type the function returns in this instance.</summary>
    public CkType Result => instance.Concrete(program.Read(instance.Function.Signature.Result));

    /// <summary>The concrete type of each parameter of <paramref name="callee"/>, in order, in that instance.</summary>
    public IReadOnlyList<CkType> Parameters(FunctionInstance callee) =>
        [.. callee.Function.Signature.Parameters.Parameters.Select(parameter => callee.Concrete(program.StoredOf(parameter)))];

    /// <summary>The variant <paramref name="pattern"/> names, as it is in this instance, or null.</summary>
    public CheckedRecord? Variant(HirPattern pattern) => Record(program.Read(pattern.Variant));

    /// <summary>The variant the field read <paramref name="field"/> reaches through, as it is in this instance, or null.</summary>
    public CheckedRecord? Through(HirField field) => Record(program.Read(field.Through));

    /// <summary>The variant <paramref name="expression"/> builds, as it is in this instance, or null.</summary>
    public CheckedRecord? Built(HirExpression expression) => Record(program.Built(expression));

    /// <summary>The leaf the operator application <paramref name="apply"/> reaches, at its concrete types in this instance.</summary>
    public ResolvedOperator Operator(HirApply apply)
    {
        var resolved = program.Read(apply.Resolved)!;
        return resolved with { At = instance.Concrete(resolved.At), Result = instance.Concrete(resolved.Result) };
    }

    /// <summary>Whether the subject of <paramref name="match"/> is known in this instance, with the arm it takes.</summary>
    public bool Picks(HirMatch match, out HirMatchArm? taken) => program.Picks(match, out taken, instance.Concrete);

    /// <summary>Whether <paramref name="block"/> runs in this instance, by the checker's one rule; a block that does not is dead here.</summary>
    public bool Runs(HirBlock block) => program.Runs(block, instance.Concrete);

    /// <summary>Whether <paramref name="choice"/> takes a branch the checker knows, with the branch and the `is` test that decided it.</summary>
    public bool Picks(HirIf choice, out HirBlock? taken, out HirTypeTest? decided) => program.Picks(choice, out taken, out decided);

    /// <summary>Whether <paramref name="test"/> holds in this instance, or null where only the running program knows.</summary>
    public bool? Decides(HirTypeTest test) => program.Decides(test, TypeOf(test.Subject));

    /// <summary>Whether <paramref name="pattern"/> narrows a type parameter rather than naming a variant.</summary>
    public bool Narrows(HirPattern pattern) => program.Narrower(pattern) is not null;

    /// <summary>The value the checker knows <paramref name="expression"/> holds, or null.</summary>
    public Int128? Known(HirExpression expression) => expression.Accept(program.Known);

    /// <summary>The bytes the checker decoded from the string literal <paramref name="text"/>.</summary>
    public byte[] Bytes(HirString text) => program.Read(text.Bytes)!;

    /// <summary>The N of `while&lt;N&gt;`, which the checker knows.</summary>
    public Int128 Most(HirWhile head) => program.Read(head.Most)!.Value;

    /// <summary>The N of `for i in N`, which the checker knows, or null for a `for` over a list.</summary>
    public Int128? Most(HirOver head) => program.Read(head.Most);

    /// <summary>The list whose live length <paramref name="call"/>, a `xs.len()`, reads, or null for any other call.</summary>
    public HirExpression? Length(HirCall call) => program.Read(call.Length);

    /// <summary>The site the checker resolved for <paramref name="call"/> in this instance, or null where it read none.</summary>
    public CallSite? Site(HirCall call) => program.Calls.Site(call, instance.Types);

    /// <summary>The instance <paramref name="site"/> reaches from this instance, at the types the checker pins its callee to here.</summary>
    public FunctionInstance Callee(CallSite site) => new(site.Callee, program.Calls.Pinned(site, instance.Types));

    /// <summary>
    /// The record or variant <paramref name="declared"/>, which the checker named in the function, as it is here: a
    /// variant of `Option&lt;T&gt;` the variant of the instance of `Option` it is at; null for null.
    /// </summary>
    private CheckedRecord? Record(CheckedRecord? declared) =>
        declared is null ? null : program.Records.Find((RecordType)instance.Concrete(declared.Type));

    public IBodyTranslation Body { get; } = body;

    public MirFunctionBuilder Builder { get; } = new();

    /// <summary>A word local of <paramref name="type"/>, which must be one scalar: no other value lowers to a word.</summary>
    public MirLocal NewLocal(HirSpan at, string? name, CkType type) =>
        layouts.IsScalar(type) ? Builder.NewLocal(name, IntegerType.LoweringWord) : throw NotLowered.At(at, $"a value of type `{type}`");

    /// <summary>A word local of <paramref name="type"/> that <paramref name="binding"/> names from here on.</summary>
    public MirLocal Bind(HirNode binding, HirSpan at, string name, CkType type) => Remember(binding, NewLocal(at, name, type));

    /// <summary>
    /// The value stored in bytes at <paramref name="at"/>, which <paramref name="binding"/> names from here on where it
    /// lies: a local of its own, a parameter's address, or a pattern's subject or a part of it.
    /// </summary>
    public MirLocation BindAt(HirNode binding, MirLocation at) => Remember(binding, at);

    /// <summary>A local, named <paramref name="name"/> or a temporary when null, stored in the bytes of the layout of <paramref name="type"/>.</summary>
    public MirLocation StoredLocal(string? name, CkType type) => MirLocation.Stored(Builder.NewLocal(name, type));

    /// <summary>A word local, named <paramref name="name"/> or a temporary when null, that holds the address of a value stored in bytes.</summary>
    public MirLocation Pointed(string? name) => MirLocation.Pointed(Builder.NewLocal(name, IntegerType.LoweringWord));

    /// <summary>A temporary of <paramref name="type"/> that holds <paramref name="value"/>, and its read.</summary>
    public MirOperand Temporary(HirSpan at, CkType type, MirRvalue value)
    {
        var result = NewLocal(at, null, type);
        Assign(result, value);
        return new MirRead(result);
    }

    /// <summary>A word temporary that holds the address of the value at <paramref name="at"/>, and its read.</summary>
    public MirOperand Address(MirLocation at)
    {
        var word = Builder.NewLocal(null, IntegerType.LoweringWord);
        Assign(word, new MirAddress(at));
        return new MirRead(word);
    }

    /// <summary>The local <paramref name="name"/> refers to, which a binding before it declared.</summary>
    public MirLocal Local(HirName name) =>
        _locals.TryGetValue(Named.Local(Named.Of(name, program.Phase))!, out var local) ? local : throw NotLowered.At(name);

    /// <summary>Where the value stored in bytes that <paramref name="place"/> names lies, which a binding before it declared.</summary>
    public MirLocation Stored(HirExpression place) =>
        place is HirName name && _stored.TryGetValue(Named.Local(Named.Of(name, program.Phase))!, out var at) ? at : throw NotLowered.At(place);

    private MirLocal Remember(HirNode binding, MirLocal local)
    {
        _locals[binding] = local;
        return local;
    }

    private MirLocation Remember(HirNode binding, MirLocation at)
    {
        _stored[binding] = at;
        return at;
    }

    public void Assign(MirLocal target, MirOperand value) => Assign(target, new MirUse(value));

    public void Assign(MirLocal target, MirRvalue value) => Builder.Emit(new MirAssign(target, value));

    /// <summary>
    /// Whether <paramref name="word"/>, a scalar of <paramref name="format"/>, is <paramref name="constant"/>, or is not
    /// when <paramref name="negated"/>, a Bool in a temporary.
    /// </summary>
    public MirOperand Compared(HirSpan at, IntegerFormat format, MirOperand word, Int128 constant, bool negated) =>
        Temporary(at, Bool, new MirLeaf(negated ? FloorOperation.NotEqual : FloorOperation.Equal, format, [word, Constant(constant)]));

    /// <summary>
    /// The constant of <paramref name="value"/>. The checker refuses a known value past the word, so one here is a
    /// compiler bug.
    /// </summary>
    public static MirConstant Constant(Int128 value) =>
        IntegerType.LoweringWord.Holds(value)
            ? new((long)value)
            : throw new InvalidOperationException($"compiler bug: the checker let through the value {value}, past the signed 64-bit word");
}
