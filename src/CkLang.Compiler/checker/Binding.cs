using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>A local binding in scope: its type, and whether `with mut` may write it.</summary>
public sealed record Binding(CkType Type, bool Mutable)
{
    /// <summary>The binding a name refers to, or the error that it refers to none.</summary>
    public static Binding Find(Scopes<Binding> scopes, NameExpression name) =>
        scopes.TryLookup(name.Name.Text, out var binding)
            ? binding
            : throw new DiagnosticException(name.File, name.Span, $"`{name.Name.Text}` is not bound here",
                "Bind it with `let` before this use.");
}
