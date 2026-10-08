using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The integer an expression is known to be at compile time, or null. Known means what
/// tests/cktest_parked/known_arithmetic_must_fit.cktest lets the fold settle: a literal, the true of a comprehension
/// without a filter, parentheses, a coercion and an operator whose
/// Floor leaf folds, over known values, a read of a `let` without `mut` whose value is known, and an `if` whose known
/// condition takes a branch of one known expression. A `let mut` is never known. The checker notes each integer
/// literal's value here once, when it reads the literal. A fold that knows more, such as the parameters of a call flow
/// substitutes, extends this one and reads the same literals.
/// </summary>
public class KnownValues(NodeTable<BinaryExpression, ResolvedOperator> operators, NodeTable<IntegerExpression, Int128> literals,
    NodeTable<NameExpression, Node> names) : IExpressionVisitor<Int128?>
{
    /// <summary>The value of every integer literal the checker read.</summary>
    public NodeTable<IntegerExpression, Int128> Literals => literals;

    /// <summary>
    /// <paramref name="value"/>, which the compiler knows at compile time, when <paramref name="type"/> holds it. One
    /// that does not fit is refused at <paramref name="at"/>, never truncated and never left to wrap.
    /// </summary>
    public static Int128 Fit(Int128 value, CkType type, Expression at) => type.Accept(new Fitting(value, at));

    /// <summary>A `let` without `mut` holds its value at every read, so the value of each read is the let's.</summary>
    public virtual Int128? VisitName(NameExpression name) =>
        Binding.Of(name, names.Of).Held?.Accept(this);

    public Int128? VisitInteger(IntegerExpression literal) => literals.Of(literal);

    public Int128? VisitString(StringExpression literal) => null;

    public Int128? VisitList(ListExpression list) => null;

    public virtual Int128? VisitBinary(BinaryExpression binary) => Fold(binary, binary);

    /// <summary>
    /// The value of <paramref name="binary"/> over known operands. A leaf whose fold answers nothing raises on them,
    /// on a zero divisor or a shift amount outside the width, so the raise is refused at <paramref name="at"/>.
    /// </summary>
    protected Int128? Fold(BinaryExpression binary, Expression at) =>
        operators.Of(binary) is { Leaf.Fold: { } fold, At: IntegerType type } && binary.Left.Accept(this) is { } left
        && binary.Right.Accept(this) is { } right
            ? fold(type, left, right) ?? throw new DiagnosticException(at.File, at.Span,
                $"`{binary.File.Slice(binary.Span)}` raises whenever it runs: `{operators.Of(binary).Leaf}` refuses the operands {left.ToString(CultureInfo.InvariantCulture)} and {right.ToString(CultureInfo.InvariantCulture)}, which are known at compile time",
                "Write a divisor other than zero, or a shift amount from 0 to below the width.", code: ErrorCodes.KnownRaise)
            : null;

    public Int128? VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    /// <summary>
    /// A test of a data value runs at run time, like a match arm's, and a test of a guarded type parameter is decided
    /// per specialisation, which <see cref="CheckedProgram.Decides"/> answers; neither is known here.
    /// </summary>
    public Int128? VisitIs(IsExpression test) => null;

    public virtual Int128? VisitCoercion(CoercionExpression coercion) => coercion.Value.Accept(this);

    public Int128? VisitPath(PathExpression path) => null;

    public virtual Int128? VisitCall(CallExpression call) => null;

    /// <summary>A known condition takes one branch, whose value is known when that branch is one known expression.</summary>
    public Int128? VisitIf(IfExpression conditional) =>
        Picks(conditional.Choice, out var taken) && taken is { Statements.Count: 0, Tail: { } value }
            ? value.Accept(this)
            : null;

    /// <summary>
    /// The one dead-branch rule. Whether the condition of <paramref name="choice"/> is known, with the branch it takes,
    /// null for none, in <paramref name="taken"/>. The other branch is dead: the checker counts no call site in it, flow
    /// counts no read, and lowering emits nothing for it. An `if` and a comprehension's filter both choose by it.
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

    public Int128? VisitTrue(TrueExpression truth) => Int128.One;

    public Int128? VisitLambda(LambdaExpression lambda) => null;

    /// <summary>A known value fits an integer type that holds it; a value of any other type is taken as it is.</summary>
    private sealed class Fitting(Int128 value, Expression at) : ICkTypeVisitor<Int128>
    {
        public Int128 VisitInteger(IntegerType integer) =>
            integer.Holds(value)
                ? value
                : throw new DiagnosticException(at.File, at.Span,
                    $"the value {value.ToString(CultureInfo.InvariantCulture)} does not fit `{integer}`, which holds {integer.Min} to {integer.Max}; a value known at compile time is refused, never truncated",
                    "Write a value the target type holds.", code: ErrorCodes.KnownValueDoesNotFit);

        public Int128 VisitBool(BoolType truth) => value;

        public Int128 VisitList(ListType list) => value;

        public Int128 VisitRecord(RecordType record) => value;

        public Int128 VisitData(DataType data) => value;

        public Int128 VisitFn(FnType fn) => value;

        public Int128 VisitParameter(TypeParameter parameter) => value;
    }
}
