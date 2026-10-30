using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`(A or B)`, a type in parentheses, grouping only.</summary>
public sealed class GroupedTypeRef(SourceText file, Token open, TypeRef inner, Token close) : TypeRef(file)
{
    public Token Open { get; } = open;

    public TypeRef Inner { get; } = inner;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Open, Inner, Close];
}
