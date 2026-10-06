using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `config.dev.ck`: `config { File &lt;- FileSystem }`, which module answers each effect in one environment. It has no
/// module header.
/// </summary>
public sealed class ConfigFile(SourceText file, Token keyword, Token open, IReadOnlyList<ConfigBinding> bindings, Token close,
    Token endOfFile) : Node(file)
{
    public Token Keyword { get; } = keyword;

    public Token Open { get; } = open;

    public IReadOnlyList<ConfigBinding> Bindings { get; } = bindings;

    public Token Close { get; } = close;

    public Token EndOfFile { get; } = endOfFile;

    public override IEnumerable<object?> Parts() => [Keyword, Open, .. Bindings, Close, EndOfFile];
}
