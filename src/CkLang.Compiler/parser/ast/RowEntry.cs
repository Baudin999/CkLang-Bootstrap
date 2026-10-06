using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>One effect of a row, the name `Clock` or the path `console::Terminal`, and the comma after it.</summary>
public sealed class RowEntry(SourceText file, Expression effect, Token? comma) : Node(file), ISeparated
{
    public Expression Effect { get; } = effect;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Effect, Comma];
}
