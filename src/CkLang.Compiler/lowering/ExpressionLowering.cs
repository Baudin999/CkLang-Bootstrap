using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers an expression to IR and answers where its value lies. A name is the value <paramref name="name"/> finds for
/// it, a field read its record's place
/// plus the field's offset, and `xs[i]` its list's place plus the items offset plus i times the stride, after a check
/// that i lies below the live length. Every offset is the layout layer's answer. A literal read as a value is written
/// by <paramref name="literals"/>, a call lowered by <paramref name="call"/>, and an `if` by <paramref name="branch"/>; its
/// owner hands in the lookups.
/// </summary>
public sealed class ExpressionLowering(IrBuilder builder, Func<NameExpression, LoweredValue> name,
    CheckedProgram program, Layouts layouts, Words words, LiteralWriter literals, Func<CallExpression, LoweredValue> call,
    Func<IfExpression, LoweredValue> branch)
    : IExpressionVisitor<LoweredValue>
{
    private readonly IrBuilder _builder = builder;
    private readonly Func<NameExpression, LoweredValue> _name = name;
    private readonly CheckedProgram _program = program;
    private readonly Layouts _layouts = layouts;
    private readonly Words _words = words;
    private readonly LiteralWriter _literals = literals;
    private readonly Func<CallExpression, LoweredValue> _call = call;
    private readonly Func<IfExpression, LoweredValue> _branch = branch;

    public LoweredValue Lower(Expression expression) => expression.Accept(this);

    /// <summary>The place a list element lies, once <paramref name="check"/> has made its index lawful.</summary>
    public LoweredValue Element(IndexExpression index, Func<IrSlot, ListLength, IrInstruction> check)
    {
        var list = Lower(index.Target);
        var layout = (BoundedLayout)_layouts.Of(list.Stored);
        var at = _words.AsWord(Lower(index.Index));
        _builder.Emit(check(at, ListLength.Of(list.Place, layout)));
        return new LoweredValue(ListLength.ElementAt(list.Place, layout, at), ((ListType)list.Stored).Element);
    }

    /// <summary>A name reads its value, or builds the variant it names bare, as `Red` does where a Color is expected.</summary>
    public LoweredValue VisitName(NameExpression name) => _program.Variants.Has(name) ? Temporary(name) : _name(name);

    public LoweredValue VisitInteger(IntegerExpression literal) => _builder.Word(_builder.Constant(_program.Known.Literals.Of(literal)));

    public LoweredValue VisitString(StringExpression literal) => Temporary(literal);

    public LoweredValue VisitList(ListExpression list) => Temporary(list);

    public LoweredValue VisitRecord(RecordExpression record) => Temporary(record);

    public LoweredValue VisitComprehension(ComprehensionExpression comprehension) => Temporary(comprehension);

    public LoweredValue VisitTrue(TrueExpression truth) => _builder.Word(_builder.Constant(Int128.One));

    public LoweredValue VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public LoweredValue VisitCoercion(CoercionExpression coerce) => Converted(coerce.Value, _program.Types.Of(coerce));

    /// <summary><paramref name="expression"/> lowered and converted to <paramref name="type"/>.</summary>
    public LoweredValue Converted(Expression expression, CkType type) =>
        _words.Convert(expression, Lower(expression), _program.Types.Of(expression), type);

    /// <summary>A path read as a value names a variant, as in `Color::Red`; the checker lets through no other.</summary>
    public LoweredValue VisitPath(PathExpression path) => Temporary(path);

    public LoweredValue VisitCall(CallExpression invocation) => _call(invocation);

    public LoweredValue VisitIf(IfExpression conditional) => _branch(conditional);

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
        return _builder.Word(LeafLowering.Lower(_builder, binary, _program.Operators.Of(binary), left, right));
    }

    /// <summary>A literal or a variant read as a value is written into a temporary of the type its slot gave it.</summary>
    private LoweredValue Temporary(Expression literal)
    {
        var type = _program.Types.Of(literal);
        var slot = _builder.NewSlot(type, null);
        _literals.WriteInto(IrPlace.Of(slot), type, literal);
        return new LoweredValue(IrPlace.Of(slot), type);
    }
}
