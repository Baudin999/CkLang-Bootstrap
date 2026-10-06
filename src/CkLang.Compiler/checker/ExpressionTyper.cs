using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>Types expressions against the bindings in scope and the declared records. It stops at the first error.</summary>
public sealed class ExpressionTyper : IExpressionVisitor<CkType>
{
    private const string UndeliveredHelp = "This compiler checks a call and `if` in a stdlib unit's operator and impl bodies alone so far.";

    private readonly RecordSet _records;
    private readonly TypeResolver _types;
    private readonly OperatorResolver _operators;
    private readonly IReadOnlySet<string> _modules;

    /// <summary>A typer over <paramref name="scopes"/>, to which <paramref name="modules"/>, every module's name, are no values.</summary>
    public ExpressionTyper(Scopes<Binding> scopes, RecordSet records, TypeResolver types, OperatorResolver operators,
        IntegerType integer, IReadOnlySet<string> modules)
    {
        Scopes = scopes;
        _records = records;
        _modules = modules;
        _types = types;
        _operators = operators;
        Int = integer;
        Known = new KnownValues(Operators);
        Slots = new Slots(this);
    }

    public Slots Slots { get; }

    /// <summary>The bindings in scope, which the statements of a body push, bind and pop.</summary>
    public Scopes<Binding> Scopes { get; }

    /// <summary>The stdlib's `Int`, the type an integer literal takes.</summary>
    public IntegerType Int { get; }

    /// <summary>The type of every expression this typer read, and of every literal a slot fitted.</summary>
    public NodeTable<Expression, CkType> Types { get; } = new();

    /// <summary>The Floor leaf every operator application this typer read reached.</summary>
    public NodeTable<BinaryExpression, ResolvedOperator> Operators { get; } = new();

    /// <summary>The `let` every name this typer read refers to.</summary>
    public NodeTable<NameExpression, LetStatement> Names { get; } = new();

    /// <summary>The bytes every string literal a slot fitted stands for, its escapes decoded.</summary>
    public NodeTable<StringExpression, byte[]> Strings { get; } = new();

    public KnownValues Known { get; }

    public CkType VisitName(NameExpression name)
    {
        var binding = Binding.Find(Scopes, name);
        Names.Note(name, binding.Declaration);
        return Types.Note(name, binding.Type);
    }

    /// <summary>An integer literal is an Int, and the compiler knows its value from here on.</summary>
    public CkType VisitInteger(IntegerExpression literal)
    {
        if (!IntegerLiterals.TryRead(literal.Literal, out var value) || !Int.Holds(value))
        {
            throw new DiagnosticException(literal.File, literal.Span, $"`{literal.Literal.Text}` does not fit in an {Int}",
                $"An {Int} holds values from {Int.Min} to {Int.Max}.");
        }

        Known.Note(literal, value);
        return Types.Note(literal, Int);
    }

    public CkType VisitString(StringExpression literal) =>
        throw new DiagnosticException(literal.File, literal.Span, "a string literal takes its bound from where it is written",
            "Write it where a String<N> is expected, as in `let s: String<8> = \"hi\";`.");

    public CkType VisitList(ListExpression list) =>
        throw new DiagnosticException(list.File, list.Span, "a list literal needs a declared list type",
            "Bind it with a type, as in `let xs: List<Int, 4> = [1, 2];`.");

    /// <summary>
    /// The operands are typed first, left before right, then the operator resolves through its trait to a Floor
    /// leaf. A sum the compiler knows must fit the type it answers.
    /// </summary>
    public CkType VisitBinary(BinaryExpression binary)
    {
        var left = binary.Left.Accept(this);
        var right = binary.Right.Accept(this);
        var resolved = Operators.Note(binary, _operators.Resolve(binary, left, right));
        if (resolved.Result is IntegerType integer)
        {
            Slots.RequireHeld(binary, integer);
        }

        return Types.Note(binary, resolved.Result);
    }

    public CkType VisitParen(ParenExpression paren) => Types.Note(paren, paren.Inner.Accept(this));

    /// <summary>
    /// `a::T` is a coercion when `a` is a value, and a path when `a` names a module or a type, which a program does
    /// not write yet. A name bound in scope is a value, whatever else it names.
    /// </summary>
    public CkType VisitDoubleColon(DoubleColonExpression doubleColon)
    {
        if (doubleColon.Target is not { } written || IsPath(doubleColon.Left))
        {
            throw new DiagnosticException(doubleColon.File, doubleColon.Span,
                $"`{doubleColon.File.Slice(doubleColon.Span)}` is a path, which a program does not write yet; `::` after a value converts it",
                "Convert a value, as in `(n)::i8`.");
        }

        var target = _types.Resolve(written);
        Slots.Coerce(doubleColon.Left, target);
        return Types.Note(doubleColon, target);
    }

    public CkType VisitCall(CallExpression call) =>
        throw new DiagnosticException(call.File, call.Span, "a call is not delivered in programs yet", UndeliveredHelp);

    public CkType VisitIf(IfExpression conditional) =>
        throw new DiagnosticException(conditional.File, conditional.IfWord.Span, "`if` is not delivered in programs yet", UndeliveredHelp);

    public CkType VisitRecord(RecordExpression record) => Types.Note(record, new RecordLiterals(_records, Slots).Check(record));

    public CkType VisitField(FieldExpression field)
    {
        var type = field.Target.Accept(this);
        var found = type is RecordType record ? _records.Find(record).Field(field.Name.Text) : null;
        return found is not null ? Types.Note(field, found.Type) : throw new DiagnosticException(field.File, field.Name.Span,
            $"{type} has no field `{field.Name.Text}`", "Read a field the record declares.");
    }

    private bool IsPath(Expression left) =>
        left is NameExpression { Name.Text: var name } && !Scopes.TryLookup(name, out _)
        && (_modules.Contains(name) || _types.Declares(name));

    public CkType VisitIndex(IndexExpression index)
    {
        var list = index.Target.Accept(this) as ListType
            ?? throw new DiagnosticException(index.Target.File, index.Target.Span,
                "only a List is read by `[index]` so far", "Index a value of type List<T, N>.");
        Slots.Expect(index.Index, Int);
        var capacity = list.StoredCapacity;
        if (index.Index.Accept(Known) is { } known && (known < 0 || known >= capacity))
        {
            throw new DiagnosticException(index.Index.File, index.Index.Span, ErrorCodes.IndexOutsideBound,
                $"index {known} is outside the declared size bound {capacity}",
                $"An index of {list} lies from 0 to {capacity - 1}.");
        }

        return Types.Note(index, list.Element);
    }
}
