using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Types expressions against the `let`s in scope and the declared records and data types, and notes what it settles in
/// the program. What builds a record or a variant <paramref name="records"/> checks.
/// It stops at the first error.
/// </summary>
public sealed class ExpressionTyper(CheckedProgram program, Scopes scopes, TypeResolver resolver, OperatorResolver operators,
    ExpectedTypes expected, RecordLiterals records, Paths paths, TraitCalls traits, Func<IfExpression, CkType> branches)
    : IExpressionVisitor<CkType>
{
    private const string UndeliveredHelp = "This compiler checks a path in a stdlib unit's operator and impl bodies alone so far.";
    private const string Argument = "argument";

    /// <summary>A name reads the local it refers to; a function is a value only when it is called.</summary>
    public CkType VisitName(NameExpression name)
    {
        var declaration = scopes.Find(name);
        if (declaration is FnDecl)
        {
            throw new DiagnosticException(name.File, name.Span,
                $"`{name.Name.Text}` is a function, which is a value only when it is called",
                $"Call it, as in `{name.Name.Text}(…)`.");
        }

        program.Names.Note(name, declaration);
        return program.Types.Note(name, program.Stored.Of(declaration));
    }

    /// <summary>An integer literal is an Int, and the compiler knows its value from here on.</summary>
    public CkType VisitInteger(IntegerExpression literal)
    {
        var integer = program.Int;
        if (!IntegerLiterals.TryRead(literal.Literal, out var value) || !integer.Holds(value))
        {
            throw new DiagnosticException(literal.File, literal.Span, $"`{literal.Literal.Text}` does not fit in an {integer}",
                $"An {integer} holds values from {integer.Min} to {integer.Max}.");
        }

        program.Known.Literals.Note(literal, value);
        return program.Types.Note(literal, integer);
    }

    public CkType VisitString(StringExpression literal) =>
        throw new DiagnosticException(literal.File, literal.Span, "a string literal takes its bound from where it is written",
            "Write it where a String<N> is expected, as in `let s: String<8> = \"hi\";`.");

    public CkType VisitList(ListExpression list) =>
        throw new DiagnosticException(list.File, list.Span, "a list literal needs a declared list type",
            "Bind it with a type, as in `let xs: List<Int, 4> = [1, 2];`.");

    public CkType VisitComprehension(ComprehensionExpression comprehension) =>
        throw new DiagnosticException(comprehension.File, comprehension.Span, "a comprehension needs a declared list type",
            "Bind it with a type, as in `let doubled: List<Int, 4> = [for n in xs => n * 2];`.");

    /// <summary>The true of a comprehension without a filter is a Bool.</summary>
    public CkType VisitTrue(TrueExpression truth) => program.Types.Note(truth, program.Bool);

    /// <summary>
    /// The operands are typed first, left before right, then the operator resolves through its trait to a Floor
    /// leaf. A sum the compiler knows must fit the type it answers.
    /// </summary>
    public CkType VisitBinary(BinaryExpression binary)
    {
        var left = binary.Left.Accept(this);
        var right = binary.Right.Accept(this);
        var resolved = program.Operators.Note(binary, operators.Resolve(binary, left, right));
        if (resolved.Result is IntegerType integer)
        {
            expected.RequireHeld(binary, integer);
        }

        return program.Types.Note(binary, resolved.Result);
    }

    public CkType VisitParen(ParenExpression paren) => program.Types.Note(paren, paren.Inner.Accept(this));

    public CkType VisitCoercion(CoercionExpression coercion)
    {
        var target = resolver.Resolve(coercion.Target);
        expected.Coerce(coercion.Value, target);
        return program.Types.Note(coercion, target);
    }

    /// <summary>
    /// A path whose last name is a type was meant as a coercion, as in `x::u8`. One that starts with a type names a
    /// variant, as in `Color::Red`.
    /// </summary>
    public CkType VisitPath(PathExpression path)
    {
        var text = path.File.Slice(path.Span);
        if (path.Segments is [.., var owner, { Arguments: null } last] && resolver.Declares(last.Name.Text))
        {
            throw new DiagnosticException(path.File, path.Span,
                $"`{text}` is a path, and `{last.Name.Text}` is a type; a coercion is `{path.File.Slice(TextSpan.Cover(path.Span, owner.Span))}::<{last.Name.Text}>`",
                "`a::b` is always a path, and `::<T>` always a coercion.");
        }

        return resolver.Declares(path.Segments[0].Name.Text)
            ? program.Types.Note(path, records.Check(path))
            : throw new DiagnosticException(path.File, path.Span, $"`{text}` is a path, which is not delivered in programs yet", UndeliveredHelp);
    }

    /// <summary>`Floor::iadd::&lt;i8&gt;(a, b)` converts a path; the type arguments belong on its last name.</summary>
    public CkType VisitCall(CallExpression call)
    {
        if (call.Callee is CoercionExpression { Value: PathExpression path } coercion)
        {
            var named = $"{call.File.Slice(path.Span)}<{call.File.Slice(coercion.Target.Span)}>";
            throw new DiagnosticException(call.File, coercion.Span,
                $"`{call.File.Slice(coercion.Span)}` converts a path; type arguments sit on the name, as in `{named}(…)`",
                "`::<T>` is always a coercion, and a path's type arguments follow the name they belong to.");
        }

        var callee = Callee(call);
        FitArguments(call, callee);
        program.Calls.Add(call, callee);
        return program.Types.Note(call, program.Results.Of(callee.Function));
    }

    /// <summary>An `if` whose value is used; its owner, the reader of statements, checks its branches.</summary>
    public CkType VisitIf(IfExpression conditional) => program.Types.Note(conditional, branches(conditional));

    public CkType VisitRecord(RecordExpression record) => program.Types.Note(record, records.Check(record));

    public CkType VisitField(FieldExpression field)
    {
        var type = field.Target.Accept(this);
        var found = type is RecordType record ? program.Records.Find(record).Field(field.Name.Text) : null;
        return found is not null ? program.Types.Note(field, found.Type) : throw new DiagnosticException(field.File, field.Name.Span,
            $"{type} has no field `{field.Name.Text}`", "Read a field the record declares.");
    }

    public CkType VisitIndex(IndexExpression index)
    {
        var list = index.Target.Accept(this) as ListType
            ?? throw new DiagnosticException(index.Target.File, index.Target.Span,
                "only a List is read by `[index]` so far", "Index a value of type List<T, N>.");
        expected.Expect(index.Index, program.Int);
        var capacity = list.StoredCapacity;
        if (index.Index.Accept(program.Known) is { } known && (known < 0 || known >= capacity))
        {
            throw new DiagnosticException(index.Index.File, index.Index.Span,
                $"index {known} is outside the declared size bound {capacity}",
                $"An index of {list} lies from 0 to {capacity - 1}.", code: ErrorCodes.IndexOutsideBound);
        }

        return program.Types.Note(index, list.Element);
    }

    /// <summary>
    /// The function a call reaches: a function of this module by its bare name, one of another module or an effect's
    /// provider by its path, or an impl's method by its trait's path or on a value.
    /// </summary>
    private ResolvedCall Callee(CallExpression call)
    {
        IReadOnlyList<Expression> arguments = [.. call.Arguments.Select(argument => argument.Value)];
        if (call.Callee is PathExpression trait && traits.Reaches(trait))
        {
            return traits.Resolve(trait, call, arguments);
        }

        if (call.Callee is FieldExpression method)
        {
            return traits.Resolve(method, arguments);
        }

        if (call.Callee is PathExpression path && path.Segments.All(segment => segment.Arguments is null))
        {
            return paths.Resolve(path, arguments);
        }

        if (call.Callee is not NameExpression callee)
        {
            throw new DiagnosticException(call.File, call.Callee.Span,
                $"a call is not delivered in programs yet through `{call.File.Slice(call.Callee.Span)}`",
                "Call a function by its name, as in `add(a, b)`, or by its path, as in `Util::double(4)`.");
        }

        var function = scopes.Find(callee) as FnDecl
            ?? throw new DiagnosticException(callee.File, callee.Span, $"`{callee.Name.Text}` is not a function",
                "Call a function this module declares.");
        return new ResolvedCall(function, null, arguments, 0);
    }

    /// <summary>
    /// One value per parameter, each fitted to its parameter's type the way a `let` fits its value, except a receiver,
    /// whose type found the callee.
    /// </summary>
    private void FitArguments(CallExpression call, ResolvedCall callee)
    {
        var parameters = callee.Function.Signature.Parameters.Parameters;
        if (callee.Arguments.Count != parameters.Count)
        {
            throw new DiagnosticException(call.File, call.Span,
                $"expected {Plural.Of(parameters.Count, Argument)}, found {callee.Arguments.Count}",
                $"`{callee.Function.Name.Text}` declares {Plural.Of(parameters.Count, Argument)}; pass one per parameter.", code: ErrorCodes.Arity);
        }

        foreach (var (argument, parameter) in callee.Arguments.Zip(parameters).Skip(callee.Typed))
        {
            expected.Coerce(argument, program.Stored.Of(parameter));
        }
    }
}
