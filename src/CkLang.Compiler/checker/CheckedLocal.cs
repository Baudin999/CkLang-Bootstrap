using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>A `let` binding of a checked function: its declaration and the type it stores.</summary>
public sealed record CheckedLocal(string Function, LetStatement Declaration, CkType Type)
{
    public Token Name => Declaration.Name;

    /// <summary>`function.local`, the name a layout report gives it.</summary>
    public string QualifiedName => $"{Function}.{Name.Text}";
}
