using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`8` of `List&lt;Int, size: 8&gt;`: an integer size a type takes.</summary>
public sealed class SizeRef(SourceText file, Token integer) : ArgumentRef(file)
{
    public Token Integer { get; } = integer;

    public override IEnumerable<object?> Parts() => [Integer];
}
