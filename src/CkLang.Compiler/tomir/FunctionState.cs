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

    public CheckedProgram Program => program;

    public Layouts Layouts => layouts;

    /// <summary>The concrete type of <paramref name="expression"/> in this instance.</summary>
    public CkType TypeOf(HirExpression expression) => instance.TypeOf(program, expression);

    /// <summary>The concrete type the local <paramref name="local"/> holds in this instance.</summary>
    public CkType StoredOf(HirNode local) => instance.StoredOf(program, local);

    /// <summary><paramref name="type"/>, written in the function, as the concrete type it is in this instance.</summary>
    public CkType Concrete(CkType type) => instance.Concrete(type);

    /// <summary>The record or variant <paramref name="declared"/>, which the checker named in the function, as it is in this instance.</summary>
    public CheckedRecord? Concrete(CheckedRecord? declared) => instance.Concrete(program, declared);

    /// <summary>Whether <paramref name="block"/> runs in this instance, by the checker's one rule; a block that does not is dead here.</summary>
    public bool Runs(HirBlock block) => program.Runs(block, instance.Concrete);

    /// <summary>The site the checker resolved for <paramref name="call"/> in this instance, or null where it read none.</summary>
    public CallSite? Site(HirCall call) => program.Calls.Site(call, instance.Types);

    /// <summary>The instance <paramref name="site"/> reaches from this instance, at the types the checker pins its callee to here.</summary>
    public FunctionInstance Callee(CallSite site) => new(site.Callee, program.Calls.Pinned(site, instance.Types));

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
        Temporary(at, program.Bool, new MirLeaf(negated ? FloorOperation.NotEqual : FloorOperation.Equal, format, [word, Constant(constant)]));

    /// <summary>
    /// The constant of <paramref name="value"/>. The checker refuses a known value past the word, so one here is a
    /// compiler bug.
    /// </summary>
    public static MirConstant Constant(Int128 value) =>
        IntegerType.LoweringWord.Holds(value)
            ? new((long)value)
            : throw new InvalidOperationException($"compiler bug: the checker let through the value {value}, past the signed 64-bit word");
}
