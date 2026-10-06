using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers an expression to IR and answers where its value lies. A name is the slot of the `let` the checker found for
/// it, a field read its record's place
/// plus the field's offset, and `xs[i]` its list's place plus the items offset plus i times the stride, after a check
/// that i lies below the live length. Every offset is the layout layer's answer.
/// </summary>
public sealed class ExpressionLowering : IExpressionVisitor<LoweredValue>
{
    private readonly IrBuilder _builder;
    private readonly IReadOnlyDictionary<LetStatement, IrSlot> _slots;
    private readonly NodeTable<Expression, CkType> _types;
    private readonly NodeTable<BinaryExpression, ResolvedOperator> _operators;
    private readonly NodeTable<NameExpression, LetStatement> _names;
    private readonly KnownValues _known;
    private readonly Layouts _layouts;
    private readonly Words _words;
    private readonly LiteralWriter _literals;

    public ExpressionLowering(IrBuilder builder, IReadOnlyDictionary<LetStatement, IrSlot> slots, CheckedProgram program,
        Layouts layouts)
    {
        _builder = builder;
        _slots = slots;
        _types = program.Types;
        _operators = program.Operators;
        _names = program.Names;
        _known = program.Known;
        _layouts = layouts;
        _words = new Words(builder, layouts, program.Known);
        _literals = new LiteralWriter(this, builder, _words, layouts, program.Strings);
    }

    public Words Words => _words;

    public LiteralWriter Literals => _literals;

    public CkType TypeOf(Expression expression) => _types.Of(expression);

    public LoweredValue Lower(Expression expression) => expression.Accept(this);

    /// <summary>The place a list element lies, once <paramref name="check"/> has made its index lawful.</summary>
    public LoweredValue Element(IndexExpression index, Func<IrSlot, ListLength, IrInstruction> check)
    {
        var list = Lower(index.Target);
        var layout = (BoundedLayout)_layouts.Of(list.Stored);
        var at = _words.AsWord(Lower(index.Index));
        _builder.Emit(check(at, ListLength.Of(list.Place, layout)));
        return new LoweredValue(list.Place.Plus(layout.ItemsOffset).Scaled(at, layout.Stride), ((ListType)list.Stored).Element);
    }

    public LoweredValue VisitName(NameExpression name) =>
        _slots.TryGetValue(_names.Of(name), out var slot)
            ? new LoweredValue(IrPlace.Of(slot), _types.Of(name))
            : throw new InvalidOperationException($"`{name.Name.Text}` is read before its `let` lowered");

    public LoweredValue VisitInteger(IntegerExpression literal) => _builder.Word(_builder.Constant(_known.Of(literal)));

    public LoweredValue VisitString(StringExpression literal) => Temporary(literal);

    public LoweredValue VisitList(ListExpression list) => Temporary(list);

    public LoweredValue VisitRecord(RecordExpression record) => Temporary(record);

    public LoweredValue VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public LoweredValue VisitCoercion(CoercionExpression coerce) =>
        _words.Convert(coerce.Value, Lower(coerce.Value), TypeOf(coerce.Value), TypeOf(coerce));

    public LoweredValue VisitPath(PathExpression path) => throw new InvalidOperationException("the checker let through a path");

    public LoweredValue VisitCall(CallExpression call) =>
        throw new InvalidOperationException("the checker let through a call");

    public LoweredValue VisitIf(IfExpression conditional) =>
        throw new InvalidOperationException("the checker let through an `if`");

    public LoweredValue VisitField(FieldExpression field)
    {
        var record = Lower(field.Target);
        var layout = ((RecordLayout)_layouts.Of(record.Stored)).Field(field.Name.Text);
        return new LoweredValue(record.Place.Plus(layout.Offset), layout.Type);
    }

    public LoweredValue VisitIndex(IndexExpression index) =>
        Element(index, (at, length) => new IrCheckRead(at, length.Place, length.Kind));

    /// <summary>The operands lower left before right, then the leaf the checker resolved lowers over their words.</summary>
    public LoweredValue VisitBinary(BinaryExpression binary)
    {
        var left = _words.AsWord(Lower(binary.Left));
        var right = _words.AsWord(Lower(binary.Right));
        return _builder.Word(LeafLowering.Lower(_builder, binary, _operators.Of(binary), left, right));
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
