using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers an expression to IR and answers the slot that holds its value. A well-typed form this slice cannot lower
/// yet is refused by name.
/// </summary>
public sealed class ExpressionLowering : IExpressionVisitor<IrSlot>
{
    private const string LowersSoFar = "This compiler lowers Int and Bool values so far.";

    private readonly IrBuilder _builder;
    private readonly Scopes<IrSlot> _scopes;

    public ExpressionLowering(IrBuilder builder, Scopes<IrSlot> scopes)
    {
        _builder = builder;
        _scopes = scopes;
    }

    public IrSlot VisitName(NameExpression name) =>
        _scopes.TryLookup(name.Name.Text, out var slot)
            ? slot
            : throw new InvalidOperationException($"the checker let through the unbound name `{name.Name.Text}`");

    public IrSlot VisitInteger(IntegerExpression literal) => _builder.Constant(IntegerLiterals.Read(literal.Literal));

    public IrSlot VisitString(StringExpression literal) =>
        throw new DiagnosticException(literal.File, literal.Span, "a String value does not lower to native code yet", LowersSoFar);

    public IrSlot VisitList(ListExpression list) =>
        throw new DiagnosticException(list.File, list.Span, "a List value does not lower to native code yet", LowersSoFar);

    public IrSlot VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public IrSlot VisitCoerce(CoerceExpression coerce) =>
        throw new DiagnosticException(coerce.File, coerce.Span, "a `::` coercion does not lower to native code yet", LowersSoFar);

    public IrSlot VisitRecord(RecordExpression record) =>
        throw new DiagnosticException(record.File, record.Span, "a record value does not lower to native code yet", LowersSoFar);

    public IrSlot VisitField(FieldExpression field) =>
        throw new DiagnosticException(field.File, field.Span, "a field read does not lower to native code yet", LowersSoFar);

    public IrSlot VisitIndex(IndexExpression index) =>
        throw new DiagnosticException(index.File, index.Span, "a list index does not lower to native code yet", LowersSoFar);

    public IrSlot VisitBinary(BinaryExpression binary)
    {
        var left = binary.Left.Accept(this);
        var right = binary.Right.Accept(this);
        var target = _builder.NewSlot();
        _builder.Emit(binary.Operator.Text == Syntax.Plus
            ? new IrAdd(target, left, right)
            : new IrLess(target, left, right));
        return target;
    }
}
