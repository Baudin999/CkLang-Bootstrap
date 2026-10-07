using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Nested name scopes, innermost first on lookup. A name is declared by a `let`, a parameter or a function of the
/// module, the outermost scope. Only the checker resolves a name; it records each name's declaration, and every later
/// phase reads that record.
/// </summary>
public sealed class Scopes
{
    private readonly Stack<Dictionary<string, Node>> _stack = new();

    public void Push() => _stack.Push(new Dictionary<string, Node>(StringComparer.Ordinal));

    public void Pop() => _stack.Pop();

    public void Bind(Token name, Node declaration) => _stack.Peek()[name.Text] = declaration;

    /// <summary>The declaration a name refers to, or the error that it refers to none.</summary>
    public Node Find(NameExpression name) =>
        Bound(name) ?? throw new DiagnosticException(name.File, name.Span, $"`{name.Name.Text}` is not bound here",
            "Bind it with `let` before this use.");

    /// <summary>The declaration a name refers to, or null when it refers to none.</summary>
    public Node? Bound(NameExpression name)
    {
        foreach (var scope in _stack)
        {
            if (scope.TryGetValue(name.Name.Text, out var declaration))
            {
                return declaration;
            }
        }

        return null;
    }
}
