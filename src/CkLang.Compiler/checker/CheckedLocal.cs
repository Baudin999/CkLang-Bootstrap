using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>A `let` binding of a checked function: where it is declared and the type it stores.</summary>
public sealed record CheckedLocal(string Function, Token Name, CkType Type)
{
    /// <summary>`function.local`, the name a layout report gives it.</summary>
    public string QualifiedName => $"{Function}.{Name.Text}";
}
