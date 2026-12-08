using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`Ping {}`, one entry of a config's actor list: the actor's type, and its braces, which hold no field yet.</summary>
public sealed class ConfigActor(SourceText file, Token name, Token open, Token close, Token? comma) : Node(file), ISeparated
{
    public Token Name { get; } = name;

    public Token Open { get; } = open;

    public Token Close { get; } = close;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Name, Open, Close, Comma];
}
