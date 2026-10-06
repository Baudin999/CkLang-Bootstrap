using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>Checks the declarations and statements of a parsed project. It stops at the first error.</summary>
public sealed class TypeChecker : IStatementVisitor
{
    private readonly Scopes<Binding> _scopes = new();
    private readonly ExpressionTyper _types;

    private TypeChecker()
    {
        _types = new ExpressionTyper(_scopes);
    }

    public static void Check(IEnumerable<SourceFile> files)
    {
        var checker = new TypeChecker();
        foreach (var item in files.SelectMany(file => file.Items))
        {
            checker.CheckItem(item);
        }
    }

    public void VisitLet(LetStatement let)
    {
        var type = Resolve(let.Type);
        _types.Expect(let.Value, type);
        _scopes.Bind(let.Name.Text, new Binding(type, let.Mut is not null));
    }

    public void VisitWithMut(WithMutStatement write)
    {
        var binding = Binding.Find(_scopes, write.Target);
        if (!binding.Mutable)
        {
            throw new DiagnosticException(write.Target.File, write.Target.Span,
                $"`{write.Target.Name.Text}` is not declared `mut`, so `with mut` cannot write it",
                $"Declare it as `let mut {write.Target.Name.Text}: {binding.Type} = ...;`.");
        }

        _types.Expect(write.Value, binding.Type);
    }

    public void VisitWhile(WhileStatement loop)
    {
        if (!IntegerLiterals.TryRead(loop.Bound, out var bound) || bound <= 0)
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

        _types.Expect(loop.Condition, CkType.Bool);
        _scopes.Push();
        CheckStatements(loop.Body);
        _scopes.Pop();
    }

    private void CheckItem(Item item)
    {
        if (item is ConstDecl constant)
        {
            _types.Expect(constant.Value, Resolve(constant.Type));
        }
        else if (item is FnDecl fn)
        {
            CheckFn(fn);
        }
    }

    private void CheckFn(FnDecl fn)
    {
        var returns = Resolve(fn.ReturnType);
        var tail = fn.Body.Tail ?? throw new DiagnosticException(fn.Body.File, fn.Body.Span,
            $"`{fn.Name.Text}` returns {returns}, but its body ends without a value",
            "End the body with an expression of the return type, without a `;`.");
        _scopes.Push();
        CheckStatements(fn.Body);
        _types.Expect(tail, returns);
        _scopes.Pop();
    }

    private void CheckStatements(Block block)
    {
        foreach (var statement in block.Statements)
        {
            statement.Accept(this);
        }
    }

    private static CkType Resolve(TypeRef type)
    {
        if (type.Argument is null && CkType.Scalars.TryGetValue(type.Name.Text, out var scalar))
        {
            return scalar;
        }

        if (type.Argument is not null && type.Name.Text == CkType.ListName)
        {
            return CkType.ListOf(Resolve(type.Argument.Type));
        }

        throw new DiagnosticException(type.File, type.Span,
            $"the type `{type.File.Slice(type.Span)}` is not known here",
            "This compiler knows Int, Bool, String and List<T> so far.");
    }
}
