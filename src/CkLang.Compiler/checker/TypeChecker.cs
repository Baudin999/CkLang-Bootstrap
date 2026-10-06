using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>Checks the declarations and statements of a parsed project. It stops at the first error.</summary>
public sealed class TypeChecker : IStatementVisitor
{
    /// <summary>The type an integer literal takes, which Types.ck declares.</summary>
    private const string IntName = "Int";

    private readonly Scopes<Binding> _scopes;
    private readonly List<CheckedLocal> _locals = [];
    private readonly NodeTable<WhileStatement, Int128> _bounds = new();
    private readonly TypeResolver _resolver;
    private readonly ExpressionTyper _types;
    private readonly CkType _truth;
    private string _function = string.Empty;

    private TypeChecker(ExpressionTyper types, TypeResolver resolver, CkType truth)
    {
        _resolver = resolver;
        _truth = truth;
        _types = types;
        _scopes = types.Scopes;
    }

    /// <summary>
    /// Checks a program against the stdlib units: their leaves and aliases are its types, their impls its operators,
    /// which <paramref name="operators"/> maps by glyph. One resolver reads the types of both, so a record may not take
    /// a stdlib type's name. `Int` and `Bool`, the types every program needs, must be among them.
    /// </summary>
    public static CheckedProgram Check(IReadOnlyList<SourceFile> files, IReadOnlyList<SourceFile> stdlib, OperatorTable operators)
    {
        var items = files.SelectMany(file => file.Items).ToList();
        ProgramItems.Require(items);
        var declarations = items.OfType<RecordDecl>().ToList();
        var scalars = Scalars.Of(stdlib);
        var resolver = new TypeResolver(RecordDeclarations.Names(declarations, scalars), scalars);
        var operatorResolver = new OperatorResolver(TraitRoster.Of(stdlib, scalars, operators), resolver);
        var records = new RecordSet([.. declarations.Select(declaration => RecordDeclarations.Resolve(declaration, resolver))]);
        var integer = resolver.Required(IntName, stdlib[^1]) as IntegerType
            ?? throw new DiagnosticException(stdlib[^1].File, stdlib[^1].Module.Name.Span, ErrorCodes.UnknownType,
                $"the stdlib's `{IntName}` is not an integer type", $"Declare `{IntName}` as an alias of an integer leaf.");
        var modules = new HashSet<string>([.. files.Concat(stdlib).Select(file => file.Module.Name.Text)], StringComparer.Ordinal);
        var checker = new TypeChecker(new ExpressionTyper(new Scopes<Binding>(), records, resolver, operatorResolver, integer, modules),
            resolver, resolver.Required(BoolType.BoolName, stdlib[^1]));
        foreach (var item in items)
        {
            checker.CheckItem(item);
        }

        var typer = checker._types;
        return new CheckedProgram(records, checker._locals, typer.Types, typer.Operators, typer.Names, typer.Known,
            typer.Strings, checker._bounds, integer);
    }

    public void VisitLet(LetStatement let)
    {
        var type = _resolver.ResolveStored(let.Type);
        _types.Slots.Coerce(let.Value, type);
        _scopes.Bind(let.Name.Text, new Binding(let, type));
        _locals.Add(new CheckedLocal(_function, let, type));
    }

    public void VisitWithMut(WithMutStatement write)
    {
        var root = Places.Root(write.Target);
        var binding = Binding.Find(_scopes, root);
        if (!binding.Mutable)
        {
            throw new DiagnosticException(root.File, root.Span,
                $"`{root.Name.Text}` is not declared `mut`, so `with mut` cannot write it",
                $"Declare it as `let mut {root.Name.Text}: {binding.Type} = ...;`.");
        }

        _types.Slots.Expect(write.Value, write.Target.Accept(_types));
    }

    public void VisitWhile(WhileStatement loop)
    {
        if (!IntegerLiterals.TryRead(loop.Bound, out var bound) || bound <= 0 || !_types.Int.Holds(bound))
        {
            throw new DiagnosticException(loop.File, loop.Bound.Span, null,
                $"the iteration bound `{loop.Bound.Text}` is not a positive Int",
                "Write the most iterations this loop may take, a number from 1 up.");
        }

        if (loop.Body.Tail is not null)
        {
            throw new DiagnosticException(loop.Body.Tail.File, loop.Body.Tail.Span,
                "a loop body has no value, so it cannot end with an expression",
                "Write the expression as a statement, or move it after the loop.");
        }

        _bounds.Note(loop, bound);
        _types.Slots.Expect(loop.Condition, _truth);
        _scopes.Push();
        CheckStatements(loop.Body.Statements);
        _scopes.Pop();
    }

    private void CheckItem(Item item)
    {
        if (item is ConstDecl constant)
        {
            _types.Slots.Expect(constant.Value, _resolver.Resolve(constant.Type));
        }
        else if (item is FnDecl fn)
        {
            CheckFn(fn);
        }
    }

    private void CheckFn(FnDecl fn)
    {
        var returns = _resolver.ResolveStored(fn.Signature.Returns);
        var body = fn.Body!;
        var tail = body.Tail ?? throw new DiagnosticException(body.File, body.Span,
            $"`{fn.Name.Text}` returns {returns}, but its body ends without a value",
            "End the body with an expression of the return type, without a `;`.");
        _function = fn.Name.Text;
        _scopes.Push();
        CheckStatements(body.Statements);
        _types.Slots.Expect(tail, returns);
        _scopes.Pop();
    }

    private void CheckStatements(IEnumerable<Statement> statements)
    {
        foreach (var statement in statements)
        {
            statement.Accept(this);
        }
    }
}
