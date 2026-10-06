using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Nested name scopes, innermost first on lookup. Only the checker resolves a name; it records each name's `let`, and
/// every later phase reads that record.
/// </summary>
public sealed class Scopes
{
    private readonly Stack<Dictionary<string, LetStatement>> _stack = new();

    public void Push() => _stack.Push(new Dictionary<string, LetStatement>(StringComparer.Ordinal));

    public void Pop() => _stack.Pop();

    public void Bind(LetStatement let) => _stack.Peek()[let.Name.Text] = let;

    /// <summary>The `let` a name refers to, or the error that it refers to none.</summary>
    public LetStatement Find(NameExpression name)
    {
        foreach (var scope in _stack)
        {
            if (scope.TryGetValue(name.Name.Text, out var let))
            {
                return let;
            }
        }

        throw new DiagnosticException(name.File, name.Span, $"`{name.Name.Text}` is not bound here",
            "Bind it with `let` before this use.");
    }
}
