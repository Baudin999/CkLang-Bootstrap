using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Where the translation of one function stands: the program it reads, the translation of its body, the function it
/// builds, and the local each binding of the HIR took.
/// </summary>
public sealed class FunctionState(CheckedProgram program, Layouts layouts, IBodyTranslation body)
{
    private readonly Dictionary<HirNode, MirLocal> _locals = new(ReferenceEqualityComparer.Instance);

    public CheckedProgram Program => program;

    public Layouts Layouts => layouts;

    public IBodyTranslation Body { get; } = body;

    public MirFunctionBuilder Builder { get; } = new();

    /// <summary>A word local of <paramref name="type"/>, which must be one scalar: no other value lowers to a word.</summary>
    public MirLocal NewLocal(HirSpan at, string? name, CkType type) =>
        layouts.IsScalar(type) ? Builder.NewLocal(name, IntegerType.LoweringWord) : throw NotLowered.At(at, $"a value of type `{type}`");

    /// <summary>A word local of <paramref name="type"/> that <paramref name="binding"/> names from here on.</summary>
    public MirLocal Bind(HirNode binding, HirSpan at, string name, CkType type) => Remember(binding, NewLocal(at, name, type));

    /// <summary>
    /// A local stored as the list <paramref name="type"/> that <paramref name="binding"/> names from here on. Only a list
    /// of scalars lowers yet.
    /// </summary>
    public MirLocal BindList(HirNode binding, HirSpan at, string name, ListType type) =>
        Remember(binding, layouts.IsScalar(type.Element) ? Builder.NewLocal(name, type) : throw NotLowered.At(at, $"a value of type `{type}`"));

    /// <summary>The local <paramref name="name"/> refers to, which a binding before it declared.</summary>
    public MirLocal Local(HirName name) =>
        _locals.TryGetValue(Named.Local(Named.Of(name, program.Phase))!, out var local) ? local : throw NotLowered.At(name);

    private MirLocal Remember(HirNode binding, MirLocal local)
    {
        _locals[binding] = local;
        return local;
    }

    public void Assign(MirLocal target, MirOperand value) => Builder.Emit(new MirAssign(target, new MirUse(value)));

    /// <summary>Raises unless <paramref name="value"/> is one <paramref name="type"/> holds, its bounds taken inside the word.</summary>
    public void CheckFits(MirOperand value, IntegerType type)
    {
        var word = IntegerType.LoweringWord;
        Builder.Emit(new MirCheckFits(value, (long)Int128.Max(type.Min, word.Min), (long)Int128.Min(type.Max, word.Max)));
    }

    /// <summary>
    /// The constant of <paramref name="value"/>. The checker refuses a known value past the word, so one here is a
    /// compiler bug.
    /// </summary>
    public static MirConstant Constant(Int128 value) =>
        IntegerType.LoweringWord.Holds(value)
            ? new((long)value)
            : throw new InvalidOperationException($"compiler bug: the checker let through the value {value}, past the signed 64-bit word");
}
