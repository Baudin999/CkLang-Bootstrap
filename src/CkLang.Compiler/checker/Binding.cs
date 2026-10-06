using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>A local binding in scope: the `let` that declared it, and the type it stores.</summary>
public sealed record Binding(LetStatement Declaration, CkType Type)
{
    /// <summary>Whether `with mut` may write it.</summary>
    public bool Mutable => Declaration.Mut is not null;

    /// <summary>The binding a name refers to, or the error that it refers to none.</summary>
    public static Binding Find(Scopes<Binding> scopes, NameExpression name) =>
        scopes.TryLookup(name.Name.Text, out var binding)
            ? binding
            : throw new DiagnosticException(name.File, name.Span, $"`{name.Name.Text}` is not bound here",
                "Bind it with `let` before this use.");
}
