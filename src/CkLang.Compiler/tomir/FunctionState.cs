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
    public MirLocal NewLocal(HirSpan at, string? name, CkType type) => Stored(at, name, type, IntegerType.LoweringWord, [type]);

    /// <summary>A word local of <paramref name="type"/> that <paramref name="binding"/> names from here on.</summary>
    public MirLocal Bind(HirNode binding, HirSpan at, string name, CkType type) => Remember(binding, NewLocal(at, name, type));

    /// <summary>
    /// A local stored in the bytes of the layout of <paramref name="type"/>, a list or a record, that
    /// <paramref name="binding"/> names from here on. Only one whose <paramref name="held"/> values are each one scalar
    /// lowers yet.
    /// </summary>
    public MirLocal BindStored(HirNode binding, HirSpan at, string name, CkType type, IEnumerable<CkType> held) =>
        Remember(binding, Stored(at, name, type, type, held));

    /// <summary>A temporary of <paramref name="type"/> that holds <paramref name="value"/>, and its read.</summary>
    public MirOperand Temporary(HirSpan at, CkType type, MirRvalue value)
    {
        var result = NewLocal(at, null, type);
        Assign(result, value);
        return new MirRead(result);
    }

    /// <summary>The local <paramref name="name"/> refers to, which a binding before it declared.</summary>
    public MirLocal Local(HirName name) =>
        _locals.TryGetValue(Named.Local(Named.Of(name, program.Phase))!, out var local) ? local : throw NotLowered.At(name);

    /// <summary>The local <paramref name="place"/> names, which a write or an index reaches in place; any other place does not lower yet.</summary>
    public MirLocal Place(HirExpression place) => place is HirName name ? Local(name) : throw NotLowered.At(place);

    /// <summary>The work of <paramref name="expression"/>, whose value nothing reads: a name does none.</summary>
    public void Evaluate(HirExpression expression)
    {
        if (expression is not HirName)
        {
            Body.Translate(expression);
        }
    }

    /// <summary>
    /// A local of <paramref name="stored"/> for a value of <paramref name="type"/>, once each of <paramref name="held"/> is
    /// one scalar: no other value lowers yet.
    /// </summary>
    private MirLocal Stored(HirSpan at, string? name, CkType type, CkType stored, IEnumerable<CkType> held) =>
        held.All(layouts.IsScalar) ? Builder.NewLocal(name, stored) : throw NotLowered.At(at, $"a value of type `{type}`");

    private MirLocal Remember(HirNode binding, MirLocal local)
    {
        _locals[binding] = local;
        return local;
    }

    public void Assign(MirLocal target, MirOperand value) => Assign(target, new MirUse(value));

    public void Assign(MirLocal target, MirRvalue value) => Builder.Emit(new MirAssign(target, value));

    /// <summary>
    /// <paramref name="expression"/> as a value of <paramref name="type"/>, the type its place wants. Only an integer
    /// narrowing does work: a value the checker knows it already fitted, and any other is checked to fit.
    /// </summary>
    public MirOperand Converted(HirExpression expression, CkType type)
    {
        var value = Body.Translate(expression);
        if (program.TypeOf(expression) is IntegerType wide && type is IntegerType narrow && !narrow.HoldsAll(wide)
            && expression.Accept(program.Known) is null)
        {
            CheckFits(value, narrow);
        }

        return value;
    }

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
