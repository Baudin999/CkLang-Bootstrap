using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`if cond`, the filter of a list comprehension: only an element whose condition holds is written.</summary>
public sealed class ComprehensionFilter(SourceText file, Token ifWord, Expression condition) : Node(file)
{
    public Token IfWord { get; } = ifWord;

    public Expression Condition { get; } = condition;

    public override IEnumerable<object?> Parts() => [IfWord, Condition];
}
