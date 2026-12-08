using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`actors: [ Ping {}, Pong {} ]` in a config file: the actors the Supervisor starts, by their type, in order.</summary>
public sealed class ConfigActors(SourceText file, Token word, Token colon, Token open, IReadOnlyList<ConfigActor> actors, Token close) : Node(file)
{
    public Token Word { get; } = word;

    public Token Colon { get; } = colon;

    public Token Open { get; } = open;

    public IReadOnlyList<ConfigActor> Actors { get; } = actors;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Word, Colon, Open, .. Actors, Close];
}
