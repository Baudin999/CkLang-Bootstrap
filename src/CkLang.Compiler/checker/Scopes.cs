using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Nested name scopes, innermost first on lookup. A name is declared by a `let`, a parameter or a function of the
/// module, the outermost scope. Only the checker resolves a name; it records each name's declaration, and every later
/// phase reads that record. A lambda's scope is fenced: it reads the scopes around it, which it captures.
/// </summary>
public sealed class Scopes
{
    private readonly Stack<Dictionary<string, Node>> _stack = new();

    /// <summary>How many scopes lay below each fenced scope, the innermost first.</summary>
    private readonly Stack<int> _fences = new();

    public void Push() => _stack.Push(new Dictionary<string, Node>(StringComparer.Ordinal));

    public void Pop() => _stack.Pop();

    /// <summary>Opens the fenced scope of a lambda's parameters.</summary>
    public void Fence()
    {
        _fences.Push(_stack.Count);
        Push();
    }

    /// <summary>Closes the scope <see cref="Fence"/> opened.</summary>
    public void Unfence()
    {
        Pop();
        _fences.Pop();
    }

    /// <summary>Whether <paramref name="name"/> is declared outside the innermost lambda, which captures it.</summary>
    public bool Captures(NameExpression name) =>
        _fences.TryPeek(out var below) && _stack.Take(_stack.Count - below).All(scope => !scope.ContainsKey(name.Name.Text));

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
