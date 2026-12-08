using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Types a call of a named arithmetic function, `T::checked(e)`, `T::wrap(e)` or `T::clamp(e)`: e is a value of the
/// integer type T, held to T by <paramref name="expect"/>, as any value is held to the type its place expects,
/// with every claim of its arithmetic the function answers answered as a value, so one the compiler knows fails is no
/// refusal; a lambda in it is a function of its own, whose claims raise. It holds which named arithmetic function the
/// checker reads in now, so an operator and a Floor call answer their claims as it says. `wrap` and `clamp` answer T. `checked` answers
/// `T or IntegerBound`, and this is the one place the compiler knows the stdlib's `IntegerBound` by name, and which of
/// its variants answers each error a claim of arithmetic raises outside `checked`. Types.ck declares the data type;
/// how a failed claim builds its answer is the lowering's.
/// </summary>
public sealed class ArithmeticCalls(CheckedProgram program, Func<HirPathSegment, CkType> owner,
    Action<HirExpression, CkType> expect, ErrorSink sink)
{
    /// <summary>
    /// The named arithmetic function whose e the checker reads now, as `T::wrap(e)`, which answers the failures of the
    /// claims it answers as values; null where every claim raises.
    /// </summary>
    private ArithmeticSpelling? _answering;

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
    /// The first name of <paramref name="call"/>'s path, the type, and the function it calls when it calls a named
    /// arithmetic function, as `T::checked`; null for any other call.
    /// </summary>
    public static (HirPathSegment Type, ArithmeticSpelling Spelling)? Reaches(HirCall call) =>
        call.Callee is HirPath { Segments: [var type, { Symbol.Value: ArithmeticSymbol symbol }] } ? (type, symbol.Spelling) : null;

    /// <summary>
    /// Checks <paramref name="call"/> of <paramref name="spelling"/> on the type <paramref name="named"/> names, and
    /// answers that integer type: what `wrap` and `clamp` answer, and the value side of what `checked` answers.
    /// </summary>
    public IntegerType Check(HirCall call, HirPathSegment named, ArithmeticSpelling spelling)
    {
        var form = $"{Spans.Text(named.Span)}::{spelling.Name()}";
        if (owner(named) is not IntegerType type)
        {
            throw Refuse.At(sink, named.Span, $"`{form}` is {spelling.Kind()} arithmetic, which an integer type has, and `{Spans.Text(named.Span)}` is none",
                $"Name an integer type, as in `i32::{spelling.Name()}(a + b)`.", ErrorCodes.ArithmeticOfNoInteger);
        }

        if (call.Arguments is not [var value])
        {
            throw Refuse.At(sink, call.Span, $"`{form}` takes 1 value, and the call gives {call.Arguments.Count}",
                $"Give it the arithmetic it answers for, as in `{form}(a + b)`.", ErrorCodes.Arity);
        }

        Answering(spelling, () => expect(value, type));
        return type;
    }

    /// <summary>What `T::checked(e)` at <paramref name="at"/> answers, T being <paramref name="type"/>.</summary>
    public CheckedArithmetic Checked(IntegerType type, HirSpan at)
    {
        var bound = Bound(at);
        var cases = new Dictionary<RaiseKind, CheckedRecord>();
        foreach (var (kind, name) in Variants)
        {
            cases[kind] = Case(bound, name, at);
        }

        return new CheckedArithmetic(type, bound.Type, UnionType.Of([type, bound.Type], out _)!, cases);
    }

    /// <summary>The stdlib's `IntegerBound`, refused at <paramref name="at"/> when no unit declares it.</summary>
    private CheckedData Bound(HirSpan at) =>
        program.Records.NamedData(BoundName) ?? throw Refuse.At(sink, at,
            $"`{Spans.Text(at)}` answers an `{BoundName}` when its arithmetic fails, and no stdlib unit declares `data {BoundName}`",
            DeclareHelp, ErrorCodes.UnknownType);

    /// <summary>
    /// The variant <paramref name="name"/> of <paramref name="bound"/>, which holds no field, refused at
    /// <paramref name="at"/> otherwise.
    /// </summary>
    private CheckedRecord Case(CheckedData bound, string name, HirSpan at) =>
        bound.Variant(name) is { Fields.Count: 0 } variant ? variant : throw Refuse.At(sink, at,
            $"`{Spans.Text(at)}` answers `{BoundName}::{name}` when that claim fails, and the stdlib's `{BoundName}` declares no such variant without fields",
            DeclareHelp, ErrorCodes.UnknownType);

    /// <summary>
    /// <paramref name="leaf"/>, the leaf an operator application or a Floor call reaches, its claims answered as the named
    /// arithmetic function the checker reads now says; null when it reaches none.
    /// </summary>
    public ResolvedOperator? Answered(ResolvedOperator? leaf)
    {
        if (leaf is null || _answering is not { } spelling)
        {
            return leaf;
        }

        return leaf with { Spelling = spelling };
    }

    /// <summary>
    /// Runs <paramref name="check"/>, its arithmetic answering its failures as <paramref name="answering"/> says, as inside
    /// `T::wrap(e)`, and raising when it is null, as in a lambda's body, a function of its own; then the checker reads as
    /// it did before.
    /// </summary>
    public void Answering(ArithmeticSpelling? answering, Action check)
    {
        var outer = _answering;
        _answering = answering;
        try
        {
            check();
        }
        finally
        {
            _answering = outer;
        }
    }
}
