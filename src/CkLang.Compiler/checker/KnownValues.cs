using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The integer an expression is known to be at compile time, or null. Known means what
/// tests/cktest_parked/known_arithmetic_must_fit.cktest lets the fold settle: an integer literal, `true`, `false`, a
/// coercion and an operator, infix or prefix, whose Floor leaf folds over known values, a read of a `let` without `mut`
/// whose value is known, and an `if` whose known condition takes a branch of one known expression; an operator written
/// out, as `a &amp;&amp; b`, is the `if` it stands for. A `let mut` is never known. The checker writes each integer
/// literal's value once, when it reads the literal, and this reads it with <paramref name="phase"/>. A fold that knows
/// more, such as the parameters of a call flow substitutes, extends this one and reads the same literals.
/// </summary>
public class KnownValues(HirPhase phase, ErrorSink sink) : IHirExpressionVisitor<Int128?>
{
    private const string OperandSeparator = " and ";

    /// <summary>The phase of the checker, whose slots this reads.</summary>
    protected HirPhase Phase => phase;

    /// <summary>
    /// <paramref name="value"/>, which the compiler knows at compile time, when <paramref name="type"/> holds it. One
    /// that does not fit is refused at <paramref name="at"/>, never truncated and never left to wrap. An integer past
    /// the signed 64-bit word lowering carries it in is refused too, until u64 lowers.
    /// </summary>
    public static Int128 Fit(Int128 value, CkType type, HirSpan at, ErrorSink sink) => type.Accept(new Fitting(value, at, Lowered: true, sink));

    /// <summary>
    /// <paramref name="value"/> when <paramref name="type"/> holds it, as <see cref="Fit"/>, for a value lowering never
    /// carries: a step of a fold, which may pass the word on the way to a result the word holds.
    /// </summary>
    public static Int128 FitStep(Int128 value, CkType type, HirSpan at, ErrorSink sink) => type.Accept(new Fitting(value, at, Lowered: false, sink));

    /// <summary>A `let` without `mut` holds its value at every read, so the value of each read is the let's.</summary>
    public virtual Int128? VisitName(HirName name) => Named.Held(Named.Of(name, phase))?.Accept(this);

    public Int128? VisitInteger(HirInteger literal) => literal.Value.Read(phase);

    public Int128? VisitString(HirString literal) => null;

    public Int128? VisitList(HirList list) => null;

    public virtual Int128? VisitApply(HirApply application) => Fold(application, application);

    /// <summary>
    /// The value of <paramref name="application"/> when its leaf's arguments are known. A leaf whose fold answers
    /// nothing raises on them, on a zero divisor or a shift amount outside the width, so the raise is refused at
    /// <paramref name="at"/>.
    /// </summary>
    protected Int128? Fold(HirApply application, HirExpression at)
    {
        if (application.Resolved.Read(phase) is not { Leaf: { Fold: { } fold } leaf, Integer: { } type, Arguments: var arguments }
            || arguments.Count != leaf.Arity)
        {
            return null;
        }

        var values = new List<Int128>();
        foreach (var argument in arguments)
        {
            if (argument.Accept(this) is not { } value)
            {
                return null;
            }

            values.Add(value);
        }

        return fold(type, values) ?? throw Refuse.At(sink, at.Span,
            $"`{Refuse.Text(application.Span)}` raises whenever it runs: `{leaf}` refuses the operands {string.Join(OperandSeparator, values.Select(value => value.ToString(CultureInfo.InvariantCulture)))}, which are known at compile time",
            "Write a divisor other than zero, or a shift amount from 0 to below the width.", ErrorCodes.KnownRaise);
    }

    public Int128? VisitTypeTest(HirTypeTest test) => null;

    public virtual Int128? VisitCoercion(HirCoercion coercion) => coercion.Value.Accept(this);

    public Int128? VisitPath(HirPath path) => null;

    public virtual Int128? VisitCall(HirCall call) => null;

    /// <summary>A known condition takes one branch, whose value is known when that branch is one known expression.</summary>
    public virtual Int128? VisitIf(HirIf conditional) =>
        Picks(conditional, out var taken) && taken is { Statements.Count: 0, Tail: { } value } ? value.Accept(this) : null;

    /// <summary>
    /// Whether the condition of <paramref name="choice"/> is a number this knows, with the branch it takes, null for
    /// none, in <paramref name="taken"/>. <see cref="CheckedProgram.Picks(HirIf, out HirBlock?)"/>
    /// folds a choice by it when no `is` test decides it.
    /// </summary>
    public bool Picks(HirIf choice, out HirBlock? taken)
    {
        var value = choice.Condition.Accept(this);
        taken = value is null ? null : value != 0 ? choice.Then : choice.Otherwise;
        return value is not null;
    }

    /// <summary>The value of a match is not known yet; <see cref="CheckedProgram.Picks(HirMatch, out HirMatchArm?, Func{CkType, CkType}?)"/> knows the arm it takes.</summary>
    public Int128? VisitMatch(HirMatch match) => null;

    public Int128? VisitRecord(HirRecord record) => null;

    public Int128? VisitField(HirField field) => null;

    public Int128? VisitIndex(HirIndex index) => null;

    public Int128? VisitCollect(HirCollect collect) => null;

    public Int128? VisitBool(HirBool literal) => BoolType.Truth(literal.Value);

    public Int128? VisitLambda(HirLambda lambda) => null;

    /// <summary>A known value fits an integer type that holds it; a value of any other type is taken as it is.</summary>
    private sealed class Fitting(Int128 value, HirSpan at, bool Lowered, ErrorSink sink) : ICkTypeVisitor<Int128>
    {
        public Int128 VisitInteger(IntegerType integer) =>
            !integer.Holds(value)
                ? throw Refuse.At(sink, at,
                    $"the value {value.ToString(CultureInfo.InvariantCulture)} does not fit `{integer}`, which holds {integer.Min} to {integer.Max}; a value known at compile time is refused, never truncated",
                    "Write a value the target type holds.", ErrorCodes.KnownValueDoesNotFit)
                : Lowered && !IntegerType.LoweringWord.Holds(value)
                    ? throw Refuse.At(sink, at,
                        $"the value {value.ToString(CultureInfo.InvariantCulture)} fits `{integer}`, but this compiler lowers every value into a signed 64-bit word, which holds {IntegerType.LoweringWord.Min} to {IntegerType.LoweringWord.Max}",
                        "Write a value the word holds. This is a limit of this compiler until u64 lowers, not a rule of the language.",
                        ErrorCodes.PastTheWord)
                    : value;

        public Int128 VisitBool(BoolType truth) => value;

        public Int128 VisitList(ListType list) => value;

        public Int128 VisitRecord(RecordType record) => value;

        public Int128 VisitData(DataType data) => value;

        public Int128 VisitFn(FnType fn) => value;

        public Int128 VisitParameter(TypeParameter parameter) => value;

        public Int128 VisitError(ErrorType error) => value;
    }
}
