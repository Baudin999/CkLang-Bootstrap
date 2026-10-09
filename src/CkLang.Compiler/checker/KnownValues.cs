using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The integer an expression is known to be at compile time, or null. Known means what
/// tests/cktest_parked/known_arithmetic_must_fit.cktest lets the fold settle: an integer literal, `true`, `false`, the
/// true of a comprehension without a filter, parentheses, a coercion and an operator, infix or prefix, whose Floor
/// leaf folds over known values, a read of a `let` without `mut` whose value is known, and an `if` whose known condition takes a
/// branch of one known expression. A `let mut` is never known. The checker notes each integer
/// literal's value here once, when it reads the literal. A fold that knows more, such as the parameters of a call flow
/// substitutes, extends this one and reads the same literals.
/// </summary>
public class KnownValues(NodeTable<OperatorExpression, ResolvedOperator> operators, NodeTable<IntegerExpression, Int128> literals,
    NodeTable<NameExpression, Node> names) : IExpressionVisitor<Int128?>
{
    private const string OperandSeparator = " and ";

    /// <summary>The value of every integer literal the checker read.</summary>
    public NodeTable<IntegerExpression, Int128> Literals => literals;

    /// <summary>
    /// <paramref name="value"/>, which the compiler knows at compile time, when <paramref name="type"/> holds it. One
    /// that does not fit is refused at <paramref name="at"/>, never truncated and never left to wrap. An integer past
    /// the signed 64-bit word lowering carries it in is refused too, until u64 lowers.
    /// </summary>
    public static Int128 Fit(Int128 value, CkType type, Expression at) => type.Accept(new Fitting(value, at, Lowered: true));

    /// <summary>
    /// <paramref name="value"/> when <paramref name="type"/> holds it, as <see cref="Fit"/>, for a value lowering never
    /// carries: a step of a fold, which may pass the word on the way to a result the word holds.
    /// </summary>
    public static Int128 FitStep(Int128 value, CkType type, Expression at) => type.Accept(new Fitting(value, at, Lowered: false));

    /// <summary>A `let` without `mut` holds its value at every read, so the value of each read is the let's.</summary>
    public virtual Int128? VisitName(NameExpression name) =>
        Binding.Of(name, names.Of).Held?.Accept(this);

    public Int128? VisitInteger(IntegerExpression literal) => literals.Of(literal);

    public Int128? VisitString(StringExpression literal) => null;

    public Int128? VisitList(ListExpression list) => null;

    public virtual Int128? VisitOperator(OperatorExpression application) => Fold(application, application);

    /// <summary>
    /// The value of <paramref name="application"/> when its leaf's arguments are known, or, for an operator whose body
    /// is written out, when the `if` it stands for <see cref="Chooses"/> a known value. A leaf whose fold answers
    /// nothing raises on them, on a zero divisor or a shift amount outside the width, so the raise is refused at
    /// <paramref name="at"/>.
    /// </summary>
    protected Int128? Fold(OperatorExpression application, Expression at)
    {
        if (application.Written is { } written)
        {
            return Chooses(written);
        }

        if (operators.Of(application) is not { Leaf: { Fold: { } fold } leaf, Integer: { } type, Arguments: var arguments }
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

        return fold(type, values) ?? throw new DiagnosticException(at.File, at.Span,
            $"`{application.File.Slice(application.Span)}` raises whenever it runs: `{leaf}` refuses the operands {string.Join(OperandSeparator, values.Select(value => value.ToString(CultureInfo.InvariantCulture)))}, which are known at compile time",
            "Write a divisor other than zero, or a shift amount from 0 to below the width.", code: ErrorCodes.KnownRaise);
    }

    public Int128? VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public Int128? VisitIs(IsExpression test) => null;

    public virtual Int128? VisitCoercion(CoercionExpression coercion) => coercion.Value.Accept(this);

    public Int128? VisitPath(PathExpression path) => null;

    public virtual Int128? VisitCall(CallExpression call) => null;

    public Int128? VisitIf(IfExpression conditional) => Chooses(conditional.Choice);

    /// <summary>A known condition takes one branch, whose value is known when that branch is one known expression.</summary>
    private Int128? Chooses(Choice choice) =>
        Picks(choice, out var taken) && taken is { Statements.Count: 0, Tail: { } value }
            ? value.Accept(this)
            : null;

    /// <summary>
    /// Whether the condition of <paramref name="choice"/> is a number this knows, with the branch it takes, null for
    /// none, in <paramref name="taken"/>. <see cref="CheckedProgram.Picks(Choice, out Block?, Func{Expression, CkType}?)"/>
    /// folds a choice by it when no `is` test decides it.
    /// </summary>
    public bool Picks(Choice choice, out Block? taken)
    {
        var value = choice.Condition.Accept(this);
        taken = value is null ? null : value != 0 ? choice.Then : choice.Otherwise;
        return value is not null;
    }

    /// <summary>The value of a match is not known yet; <see cref="CheckedProgram.Picks"/> knows the arm it takes.</summary>
    public Int128? VisitMatch(MatchExpression match) => null;

    public Int128? VisitRecord(RecordExpression record) => null;

    public Int128? VisitField(FieldExpression field) => null;

    public Int128? VisitIndex(IndexExpression index) => null;

    public Int128? VisitComprehension(ComprehensionExpression comprehension) => null;

    public Int128? VisitBool(BoolExpression literal) => BoolType.Truth(literal.Value);

    public Int128? VisitLambda(LambdaExpression lambda) => null;

    /// <summary>A known value fits an integer type that holds it; a value of any other type is taken as it is.</summary>
    private sealed class Fitting(Int128 value, Expression at, bool Lowered) : ICkTypeVisitor<Int128>
    {
        public Int128 VisitInteger(IntegerType integer) =>
            !integer.Holds(value)
                ? throw new DiagnosticException(at.File, at.Span,
                    $"the value {value.ToString(CultureInfo.InvariantCulture)} does not fit `{integer}`, which holds {integer.Min} to {integer.Max}; a value known at compile time is refused, never truncated",
                    "Write a value the target type holds.", code: ErrorCodes.KnownValueDoesNotFit)
                : Lowered && !IntegerType.LoweringWord.Holds(value)
                    ? throw new DiagnosticException(at.File, at.Span,
                        $"the value {value.ToString(CultureInfo.InvariantCulture)} fits `{integer}`, but this compiler lowers every value into a signed 64-bit word, which holds {IntegerType.LoweringWord.Min} to {IntegerType.LoweringWord.Max}",
                        "Write a value the word holds. This is a limit of this compiler until u64 lowers, not a rule of the language.",
                        code: ErrorCodes.PastTheWord)
                    : value;

        public Int128 VisitBool(BoolType truth) => value;

        public Int128 VisitList(ListType list) => value;

        public Int128 VisitRecord(RecordType record) => value;

        public Int128 VisitData(DataType data) => value;

        public Int128 VisitFn(FnType fn) => value;

        public Int128 VisitParameter(TypeParameter parameter) => value;
    }
}
