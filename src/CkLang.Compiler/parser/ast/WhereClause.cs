using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`where T is i8 or i16, U is Foo`: one guard per type parameter, each but the last followed by a comma.</summary>
public sealed class WhereClause(SourceText file, Token keyword, IReadOnlyList<Guard> guards) : Node(file)
{
    public Token Keyword { get; } = keyword;

    public IReadOnlyList<Guard> Guards { get; } = guards;

    public override IEnumerable<object?> Parts() => [Keyword, .. Guards];
}
