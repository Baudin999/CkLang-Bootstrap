using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `config.dev.ck`: `config { File &lt;- FileSystem }`, which module answers each effect in one environment, and at
/// most one list of the actors the Supervisor starts, `actors: [ Ping {}, Pong {} ]`, in any order. It has no module
/// header.
/// </summary>
public sealed class ConfigFile(SourceText file, Token keyword, Token open, IReadOnlyList<Node> members, Token close,
    Token endOfFile) : Node(file)
{
    public Token Keyword { get; } = keyword;

    public Token Open { get; } = open;

    /// <summary>Its bindings and its actor list, as the source writes them, in source order.</summary>
    public IReadOnlyList<Node> Members { get; } = members;

    public IEnumerable<ConfigBinding> Bindings => Members.OfType<ConfigBinding>();

    /// <summary>Its list of actors, or null when it lists none.</summary>
    public ConfigActors? Actors => Members.OfType<ConfigActors>().FirstOrDefault();

    public Token Close { get; } = close;

    public Token EndOfFile { get; } = endOfFile;

    public override IEnumerable<object?> Parts() => [Keyword, Open, .. Members, Close, EndOfFile];
}
