using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`"%"` of `Literal&lt;Percent, suffix: "%"&gt;`: a text a type takes for a value parameter of text.</summary>
public sealed class TextRef(SourceText file, Token literal) : ArgumentRef(file)
{
    public Token Literal { get; } = literal;

    public override IEnumerable<object?> Parts() => [Literal];
}
