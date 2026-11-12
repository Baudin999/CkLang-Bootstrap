using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Types `T::checked(e)`: e is a value of the integer type T, and the call answers `T or IntegerBound`. The one place
/// the compiler knows the stdlib's `IntegerBound` by name, and which of its variants answers each error a claim of
/// arithmetic raises outside `checked`. Types.ck declares the data type; how a failed claim builds its variant is the
/// lowering's. e is held to T by <paramref name="expectAnswered"/>, as any value is held to the type its place expects,
/// with every claim of its arithmetic answered as a value, so one the compiler knows fails is no refusal; a lambda in it
/// is a function of its own, whose claims raise.
/// </summary>
public sealed class CheckedCalls(CheckedProgram program, Func<HirPathSegment, CkType> owner, Action<HirExpression, CkType> expectAnswered,
    ErrorSink sink)
{
    /// <summary>The name of the stdlib's data type of the errors of integer arithmetic.</summary>
    private const string BoundName = "IntegerBound";

    /// <summary>How the stdlib declares <see cref="BoundName"/>, the help where it does not.</summary>
    private const string DeclareHelp = $"Declare it in Types.ck, as `data {BoundName} {{ | Overflow | ShiftPastWidth | DivideByZero }}`.";

    /// <summary>The variant of `IntegerBound` that answers each error a claim of arithmetic raises.</summary>
    private static readonly IReadOnlyList<(RaiseKind Kind, string Variant)> Variants =
    [
        (RaiseKind.IntegerOverflow, "Overflow"),
        (RaiseKind.ShiftPastWidth, "ShiftPastWidth"),
        (RaiseKind.DivideByZero, "DivideByZero"),
    ];

    /// <summary>
    /// The first name of <paramref name="call"/>'s path, the type, when it calls `T::checked`; null for any other call.
    /// </summary>
    public static HirPathSegment? Reaches(HirCall call) =>
        call.Callee is HirPath { Segments: [var type, { Symbol.Value: CheckedSymbol }] } ? type : null;

    /// <summary>
    /// Checks <paramref name="call"/> of `checked` on the type <paramref name="named"/> names, and answers what it
    /// answers.
    /// </summary>
    public CheckedArithmetic Check(HirCall call, HirPathSegment named)
    {
        var form = $"{Refuse.Text(named.Span)}::{CheckedSymbol.Name}";
        if (owner(named) is not IntegerType type)
        {
            throw Refuse.At(sink, named.Span, $"`{form}` is checked arithmetic, which an integer type has, and `{Refuse.Text(named.Span)}` is none",
                $"Name an integer type, as in `i32::{CheckedSymbol.Name}(a + b)`.", ErrorCodes.CheckedOfNoInteger);
        }

        if (call.Arguments is not [var value])
        {
            throw Refuse.At(sink, call.Span, $"`{form}` takes 1 value, and the call gives {call.Arguments.Count}",
                $"Give it the arithmetic it checks, as in `{form}(a + b)`.", ErrorCodes.Arity);
        }

        expectAnswered(value, type);
        var bound = Bound(call.Span);
        var cases = new Dictionary<RaiseKind, CheckedRecord>();
        foreach (var (kind, name) in Variants)
        {
            cases[kind] = Case(bound, name, call.Span);
        }

        return new CheckedArithmetic(type, bound.Type, UnionType.Of([type, bound.Type], out _)!, cases);
    }

    /// <summary>The stdlib's `IntegerBound`, refused at <paramref name="at"/> when no unit declares it.</summary>
    private CheckedData Bound(HirSpan at) =>
        program.Records.NamedData(BoundName) ?? throw Refuse.At(sink, at,
            $"`{Refuse.Text(at)}` answers an `{BoundName}` when its arithmetic fails, and no stdlib unit declares `data {BoundName}`",
            DeclareHelp, ErrorCodes.UnknownType);

    /// <summary>
    /// The variant <paramref name="name"/> of <paramref name="bound"/>, which holds no field, refused at
    /// <paramref name="at"/> otherwise.
    /// </summary>
    private CheckedRecord Case(CheckedData bound, string name, HirSpan at) =>
        bound.Variant(name) is { Fields.Count: 0 } variant ? variant : throw Refuse.At(sink, at,
            $"`{Refuse.Text(at)}` answers `{BoundName}::{name}` when that claim fails, and the stdlib's `{BoundName}` declares no such variant without fields",
            DeclareHelp, ErrorCodes.UnknownType);
}
