using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers an expression to IR and answers where its value lies. A name is its slot, a field read its record's place
/// plus the field's offset, and `xs[i]` its list's place plus the items offset plus i times the stride, after a check
/// that i lies below the live length. Every offset is the layout layer's answer.
/// </summary>
public sealed class ExpressionLowering : IExpressionVisitor<LoweredValue>
{
    private readonly IrBuilder _builder;
    private readonly Scopes<IrSlot> _scopes;
    private readonly ExpressionTypes _types;
    private readonly Layouts _layouts;
    private readonly Words _words;
    private readonly LiteralWriter _literals;

    public ExpressionLowering(IrBuilder builder, Scopes<IrSlot> scopes, ExpressionTypes types, Layouts layouts)
    {
        _builder = builder;
        _scopes = scopes;
        _types = types;
        _layouts = layouts;
        _words = new Words(builder, layouts);
        _literals = new LiteralWriter(this, builder, _words, layouts);
    }

    public Words Words => _words;

    public LiteralWriter Literals => _literals;

    public CkType TypeOf(Expression expression) => _types.Of(expression);

    public LoweredValue Lower(Expression expression) => expression.Accept(this);

    /// <summary>The place a list element lies, once <paramref name="check"/> has made its index lawful.</summary>
    public LoweredValue Element(IndexExpression index, Func<IrSlot, IrPlace, IrScalar, IrInstruction> check)
    {
        var list = Lower(index.Target);
        var layout = (BoundedLayout)_layouts.Of(list.Stored);
        var at = _words.AsWord(Lower(index.Index));
        _builder.Emit(check(at, list.Place.Plus(BoundedLayout.LengthOffset), new IrScalar(layout.LengthWidth, Signed: false)));
        return new LoweredValue(list.Place.Plus(layout.ItemsOffset).Scaled(at, layout.Stride), ((ListType)list.Stored).Element);
    }

    public LoweredValue VisitName(NameExpression name) =>
        _scopes.TryLookup(name.Name.Text, out var slot)
            ? new LoweredValue(IrPlace.Of(slot), _types.Of(name))
            : throw new InvalidOperationException($"the checker let through the unbound name `{name.Name.Text}`");

    public LoweredValue VisitInteger(IntegerExpression literal) =>
        LoweredValue.Word(_builder.Constant(IntegerLiterals.Read(literal.Literal)));

    public LoweredValue VisitString(StringExpression literal) => Temporary(literal);

    public LoweredValue VisitList(ListExpression list) => Temporary(list);

    public LoweredValue VisitRecord(RecordExpression record) => Temporary(record);

    public LoweredValue VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public LoweredValue VisitCoerce(CoerceExpression coerce) =>
        _words.Convert(coerce.Value, Lower(coerce.Value), TypeOf(coerce.Value), TypeOf(coerce));

    public LoweredValue VisitField(FieldExpression field)
    {
        var record = Lower(field.Target);
        var layout = ((RecordLayout)_layouts.Of(record.Stored)).Field(field.Name.Text);
        return new LoweredValue(record.Place.Plus(layout.Offset), layout.Type);
    }

    public LoweredValue VisitIndex(IndexExpression index) =>
        Element(index, (at, length, kind) => new IrCheckRead(at, length, kind));

    /// <summary>`+` raises when its sum leaves the operands' type, `&lt;` answers 1 or 0.</summary>
    public LoweredValue VisitBinary(BinaryExpression binary)
    {
        var left = _words.AsWord(Lower(binary.Left));
        var right = _words.AsWord(Lower(binary.Right));
        var target = _builder.NewWord();
        if (binary.Operator.Text != Syntax.Plus)
        {
            _builder.Emit(new IrLess(target, left, right));
            return LoweredValue.Word(target);
        }

        _builder.Emit(new IrAdd(target, left, right));
        var sum = (IntegerType)TypeOf(binary);
        if (sum != IntegerType.Int)
        {
            _builder.Emit(new IrNarrow(target, sum.Min, sum.Max));
        }

        return LoweredValue.Word(target);
    }

    /// <summary>A literal read as a value is written into a temporary of the type its slot gave it.</summary>
    private LoweredValue Temporary(Expression literal)
    {
        var type = _types.Of(literal);
        var slot = _builder.NewSlot(type, null);
        _literals.WriteInto(IrPlace.Of(slot), type, literal);
        return new LoweredValue(IrPlace.Of(slot), type);
    }
}
