using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// A `let` of a checked function that is not generic, in source order, for the layout report;
/// <see cref="CheckedProgram.Stored"/> holds its type. A generic function's locals have a type per specialization,
/// which the report shows in each specialization's region.
/// </summary>
public sealed record CheckedLocal(FnDecl Function, LetStatement Declaration)
{
    public Token Name => Declaration.Name;

    /// <summary>`function.local`, the name a layout report gives it.</summary>
    public string QualifiedName => $"{Function.Name.Text}.{Name.Text}";
}
