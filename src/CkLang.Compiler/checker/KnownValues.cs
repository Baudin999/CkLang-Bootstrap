using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The integer an expression is known to be at compile time, or null. Known means what
/// tests/cktest_parked/known_arithmetic_must_fit.cktest lets the fold settle: a literal, parentheses, a coercion and an operator whose
/// Floor leaf folds, over known values. A local is never known. The checker notes each integer literal's value here
/// once, when it reads the literal. A fold that knows more, such as the parameters of a call flow substitutes, extends
/// this one and reads the same literals.
/// </summary>
public class KnownValues : IExpressionVisitor<Int128?>
{
    private readonly NodeTable<BinaryExpression, ResolvedOperator> _operators;
    private readonly NodeTable<IntegerExpression, Int128> _literals;

    public KnownValues(NodeTable<BinaryExpression, ResolvedOperator> operators)
        : this(operators, new())
    {
    }

    /// <summary>A fold over what <paramref name="known"/> settled: its operators and its literals.</summary>
    protected KnownValues(KnownValues known)
        : this(known._operators, known._literals)
    {
    }

    private KnownValues(NodeTable<BinaryExpression, ResolvedOperator> operators, NodeTable<IntegerExpression, Int128> literals)
    {
        _operators = operators;
        _literals = literals;
    }

    public Int128 Note(IntegerExpression literal, Int128 value) => _literals.Note(literal, value);

    /// <summary>The value of an integer literal the checker read.</summary>
    public Int128 Of(IntegerExpression literal) => _literals.Of(literal);

    public virtual Int128? VisitName(NameExpression name) => null;

    public Int128? VisitInteger(IntegerExpression literal) => Of(literal);

    public Int128? VisitString(StringExpression literal) => null;

    public Int128? VisitList(ListExpression list) => null;

    public virtual Int128? VisitBinary(BinaryExpression binary) =>
        _operators.Of(binary).Leaf.Fold is { } fold && binary.Left.Accept(this) is { } left && binary.Right.Accept(this) is { } right
            ? fold(left, right)
            : null;

    public Int128? VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public virtual Int128? VisitCoercion(CoercionExpression coercion) => coercion.Value.Accept(this);

    public Int128? VisitPath(PathExpression path) => null;

    public virtual Int128? VisitCall(CallExpression call) => null;

    public Int128? VisitIf(IfExpression conditional) => null;

    public Int128? VisitRecord(RecordExpression record) => null;

    public Int128? VisitField(FieldExpression field) => null;

    public Int128? VisitIndex(IndexExpression index) => null;
}
