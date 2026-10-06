using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers an expression to IR and answers where its value lies. A name is the value of the `let` or the parameter the
/// checker found for it, a field read its record's place
/// plus the field's offset, and `xs[i]` its list's place plus the items offset plus i times the stride, after a check
/// that i lies below the live length. Every offset is the layout layer's answer. A literal read as a value is written
/// by <paramref name="literals"/>, which its owner hands in.
/// </summary>
public sealed class ExpressionLowering(string symbol, IrBuilder builder, IReadOnlyDictionary<Node, LoweredValue> locals,
    CheckedProgram program, Layouts layouts, Words words, LiteralWriter literals, Specializations specializations)
    : IExpressionVisitor<LoweredValue>
{
    private const string CallReturn = "call_return";

    private readonly string _symbol = symbol;
    private readonly IrBuilder _builder = builder;
    private readonly IReadOnlyDictionary<Node, LoweredValue> _locals = locals;
    private readonly Specializations _specializations = specializations;
    private readonly CheckedProgram _program = program;
    private readonly Layouts _layouts = layouts;
    private readonly Words _words = words;
    private readonly LiteralWriter _literals = literals;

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
        _locals.TryGetValue(_program.Names.Of(name), out var value)
            ? value
            : throw new InvalidOperationException($"`{name.Name.Text}` is read before its `let` lowered");

    public LoweredValue VisitInteger(IntegerExpression literal) => _builder.Word(_builder.Constant(_program.Known.Of(literal)));

    public LoweredValue VisitString(StringExpression literal) => Temporary(literal);

    public LoweredValue VisitList(ListExpression list) => Temporary(list);

    public LoweredValue VisitRecord(RecordExpression record) => Temporary(record);

    public LoweredValue VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public LoweredValue VisitCoercion(CoercionExpression coerce) =>
        _words.Convert(coerce.Value, Lower(coerce.Value), _program.Types.Of(coerce.Value), _program.Types.Of(coerce));

    public LoweredValue VisitPath(PathExpression path) => throw new InvalidOperationException("the checker let through a path");

    /// <summary>
    /// Each argument lowers into a place of this function, converted to its parameter's type, and the callee is
    /// specialized to those places: nothing is copied. A value an expression computes lies in a temporary here.
    /// </summary>
    public LoweredValue VisitCall(CallExpression call)
    {
        var callee = _program.Calls.Of(call);
        var binding = call.Arguments.Zip(callee.Signature.Parameters.Parameters)
            .Select(pair => Bind(pair.First.Value, _program.Stored.Of(pair.Second)))
            .ToList();
        var result = _builder.NewWord();
        var after = _builder.NewLabel(CallReturn);
        _builder.Seal(new IrCall(_specializations.Of(callee, binding), result, after));
        _builder.Start(after);
        return _builder.Word(result);
    }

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
        return _builder.Word(LeafLowering.Lower(_builder, binary, _program.Operators.Of(binary), left, right));
    }

    /// <summary>An argument's value of its parameter's type, at a place the callee names from outside this function.</summary>
    private LoweredValue Bind(Expression argument, CkType parameter)
    {
        var value = _words.Convert(argument, Lower(argument), _program.Types.Of(argument), parameter);
        return value with { Place = value.Place.In(_symbol) };
    }

    /// <summary>A literal read as a value is written into a temporary of the type its slot gave it.</summary>
    private LoweredValue Temporary(Expression literal)
    {
        var type = _program.Types.Of(literal);
        var slot = _builder.NewSlot(type, null);
        _literals.WriteInto(IrPlace.Of(slot), type, literal);
        return new LoweredValue(IrPlace.Of(slot), type);
    }
}
