using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the declarations and statements of a parsed project. It creates the program it hands on and the parts that
/// fill it: the typer reads expressions, and the expected types fit a value to the type its place expects. It stops at
/// the first error.
/// </summary>
public sealed class TypeChecker : IStatementVisitor
{
    /// <summary>The type an integer literal takes, which Types.ck declares.</summary>
    private const string IntName = "Int";

    private readonly CheckedProgram _program;
    private readonly List<CheckedLocal> _locals;
    private readonly Scopes _scopes = new();
    private readonly TypeResolver _resolver;
    private readonly ExpressionTyper _typer;
    private readonly ExpectedTypes _expected;
    private readonly CkType _truth;
    private readonly CallGraph _calls = new();
    private string _function = string.Empty;

    private TypeChecker(CheckedProgram program, List<CheckedLocal> locals, TypeResolver resolver, OperatorResolver operators,
        CkType truth)
    {
        _program = program;
        _locals = locals;
        _resolver = resolver;
        _truth = truth;
        _expected = new ExpectedTypes(program, Type);
        _typer = new ExpressionTyper(program, _scopes, resolver, operators, _expected, _calls);
    }

    /// <summary>
    /// Checks a program against the stdlib units: their leaves and aliases are its types, their impls its operators,
    /// which <paramref name="operators"/> maps by glyph. One resolver reads the types of both, so a record may not take
    /// a stdlib type's name. `Int` and `Bool`, the types every program needs, must be among them; a missing one is
    /// reported at <paramref name="types"/>, the unit that declares the stdlib's types.
    /// </summary>
    public static CheckedProgram Check(IReadOnlyList<SourceFile> files, IReadOnlyList<SourceFile> stdlib, SourceFile types,
        OperatorTable operators)
    {
        var items = files.SelectMany(file => file.Items).ToList();
        ProgramItems.Require(items);
        var declarations = items.OfType<RecordDecl>().ToList();
        var stdlibTypes = StdlibTypes.Of(stdlib);
        var resolver = new TypeResolver(RecordDeclarations.Names(declarations, stdlibTypes), stdlibTypes);
        var operatorResolver = new OperatorResolver(TraitRoster.Of(stdlib, stdlibTypes, operators), operators, resolver);
        var records = new RecordSet([.. declarations.Select(declaration => RecordDeclarations.Resolve(declaration, resolver))]);
        var integer = resolver.Required(IntName, types) as IntegerType
            ?? throw new DiagnosticException(types.File, types.Module.Name.Span, $"the stdlib's `{IntName}` is not an integer type",
                $"Declare `{IntName}` as an alias of an integer leaf.", code: ErrorCodes.UnknownType);
        var truth = resolver.Required(BoolType.BoolName, types);
        var locals = new List<CheckedLocal>();
        var reached = new NodeTable<BinaryExpression, ResolvedOperator>();
        var program = new CheckedProgram(records, locals, new(), new(), new(), reached, new(), new(), new KnownValues(reached),
            new(), new(), integer);
        var checker = new TypeChecker(program, locals, resolver, operatorResolver, truth);
        foreach (var fn in items.OfType<FnDecl>())
        {
            checker.CheckSignature(fn);
        }

        foreach (var file in files)
        {
            checker.CheckFile(file, files);
        }

        checker._calls.RequireAcyclic();
        return program;
    }

    public void VisitLet(LetStatement let)
    {
        var type = _resolver.ResolveStored(let.Type);
        _expected.Coerce(let.Value, type);
        _program.Stored.Note(let, type);
        _scopes.Bind(let.Name, let);
        _locals.Add(new CheckedLocal(_function, let));
    }

    public void VisitWithMut(WithMutStatement write)
    {
        var root = Places.Root(write.Target);
        if (_scopes.Find(root) is not LetStatement { Mut: not null })
        {
            var type = Type(root);
            throw new DiagnosticException(root.File, root.Span,
                $"`{root.Name.Text}` is not declared `mut`, so `with mut` cannot write it",
                $"Declare it as `let mut {root.Name.Text}: {type} = ...;`.");
        }

        _expected.Expect(write.Value, Type(write.Target));
    }

    public void VisitWhile(WhileStatement loop)
    {
        if (!IntegerLiterals.TryRead(loop.Bound, out var bound) || bound <= 0 || !_program.Int.Holds(bound))
        {
            throw new DiagnosticException(loop.File, loop.Bound.Span,
                $"the iteration bound `{loop.Bound.Text}` is not a positive Int",
                "Write the most iterations this loop may take, a number from 1 up.");
        }

        if (loop.Body.Tail is not null)
        {
            throw new DiagnosticException(loop.Body.Tail.File, loop.Body.Tail.Span,
                "a loop body has no value, so it cannot end with an expression",
                "Write the expression as a statement, or move it after the loop.");
        }

        _program.Bounds.Note(loop, bound);
        _expected.Expect(loop.Condition, _truth);
        _scopes.Push();
        CheckStatements(loop.Body.Statements);
        _scopes.Pop();
    }

    /// <summary>The type of an expression, which the typer reads; the expected types reach the typer through it.</summary>
    private CkType Type(Expression expression) => expression.Accept(_typer);

    private void CheckItem(Item item)
    {
        if (item is ConstDecl constant)
        {
            _expected.Expect(constant.Value, _resolver.Resolve(constant.Type));
        }
        else if (item is FnDecl fn)
        {
            CheckFn(fn);
        }
    }

    /// <summary>The functions of a file's module are its outermost scope, so a call may name one declared later.</summary>
    private void CheckFile(SourceFile file, IReadOnlyList<SourceFile> files)
    {
        var module = file.Module.Name.Text;
        _scopes.Push();
        var functions = new HashSet<string>(StringComparer.Ordinal);
        foreach (var fn in files.Where(other => other.Module.Name.Text == module).SelectMany(other => other.Items.OfType<FnDecl>()))
        {
            if (!functions.Add(fn.Name.Text))
            {
                throw new DiagnosticException(fn.File, fn.Name.Span, $"the function `{fn.Name.Text}` is declared twice in `{module}`",
                    "Give each function of a module its own name.");
            }

            _scopes.Bind(fn.Name, fn);
        }

        foreach (var item in file.Items)
        {
            CheckItem(item);
        }

        _scopes.Pop();
    }

    /// <summary>
    /// A function's parameter and result types, settled before any body so a call may reach a function declared later.
    /// A parameter and a result are scalars so far.
    /// </summary>
    private void CheckSignature(FnDecl fn)
    {
        _program.Results.Note(fn, Scalar(fn.Signature.Returns, $"`{fn.Name.Text}` returns"));
        foreach (var parameter in fn.Signature.Parameters.Parameters)
        {
            _program.Stored.Note(parameter, Scalar(parameter.Type!, $"the parameter `{parameter.Name.Text}` is"));
        }
    }

    private CkType Scalar(TypeRef written, string subject)
    {
        var type = _resolver.ResolveStored(written);
        return type.IsScalar
            ? type
            : throw new DiagnosticException(written.File, written.Span,
                $"{subject} {type}, and a record or list parameter or result is not delivered yet",
                "Pass and return integers and Bool so far.");
    }

    private void CheckFn(FnDecl fn)
    {
        var returns = _program.Results.Of(fn);
        var body = fn.Body!;
        var tail = body.Tail ?? throw new DiagnosticException(body.File, body.Span,
            $"`{fn.Name.Text}` returns {returns}, but its body ends without a value",
            "End the body with an expression of the return type, without a `;`.");
        _function = fn.Name.Text;
        _calls.Enter(fn);
        _scopes.Push();
        foreach (var parameter in fn.Signature.Parameters.Parameters)
        {
            _scopes.Bind(parameter.Name, parameter);
        }

        CheckStatements(body.Statements);
        _expected.Expect(tail, returns);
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
