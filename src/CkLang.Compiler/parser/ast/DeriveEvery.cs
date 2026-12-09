using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`derive(*)`, one token: the newtype inherits every impl of its representation.</summary>
public sealed class DeriveEvery(SourceText file, Token token) : DeriveClause(file)
{
    public Token Token { get; } = token;

    public override IEnumerable<object?> Parts() => [Token];
}
