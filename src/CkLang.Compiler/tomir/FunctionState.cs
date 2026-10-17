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
    private readonly Dictionary<HirNode, MirLocation> _stored = new(ReferenceEqualityComparer.Instance);

    public CheckedProgram Program => program;

    public Layouts Layouts => layouts;

    public IBodyTranslation Body { get; } = body;

    public MirFunctionBuilder Builder { get; } = new();

    /// <summary>A word local of <paramref name="type"/>, which must be one scalar: no other value lowers to a word.</summary>
    public MirLocal NewLocal(HirSpan at, string? name, CkType type) =>
        layouts.IsScalar(type) ? Builder.NewLocal(name, IntegerType.LoweringWord) : throw NotLowered.At(at, $"a value of type `{type}`");

    /// <summary>A word local of <paramref name="type"/> that <paramref name="binding"/> names from here on.</summary>
    public MirLocal Bind(HirNode binding, HirSpan at, string name, CkType type) => Remember(binding, NewLocal(at, name, type));

    /// <summary>A local stored in the bytes of the layout of <paramref name="type"/> that <paramref name="binding"/> names from here on.</summary>
    public MirLocation BindStored(HirNode binding, string name, CkType type) => Remember(binding, MirLocation.Stored(Builder.NewLocal(name, type)));

    /// <summary>
    /// The value stored in bytes at <paramref name="at"/>, which <paramref name="binding"/> names from here on where it
    /// lies: a pattern's binding of its subject or of a part of it.
    /// </summary>
    public MirLocation BindAt(HirNode binding, MirLocation at) => Remember(binding, at);

    /// <summary>
    /// A word local that holds the address of the value stored in bytes that <paramref name="binding"/> names from here
    /// on, a parameter passed by pointer.
    /// </summary>
    public MirLocation BindPointed(HirNode binding, string name) => Remember(binding, Pointed(name));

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

    /// <summary>The work of <paramref name="expression"/>, whose value nothing reads: a name does none.</summary>
    public void Evaluate(HirExpression expression)
    {
        if (expression is not HirName)
        {
            Body.Translate(expression);
        }
    }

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
