using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>A `let` of a checked function, in source order, for the layout report; <see cref="CheckedProgram.Stored"/> holds its type.</summary>
public sealed record CheckedLocal(FnDecl Function, LetStatement Declaration)
{
    public Token Name => Declaration.Name;

    /// <summary>`function.local`, the name a layout report gives it.</summary>
    public string QualifiedName => $"{Function.Name.Text}.{Name.Text}";
}
