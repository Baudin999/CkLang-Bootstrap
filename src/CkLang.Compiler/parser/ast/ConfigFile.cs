using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `config.dev.ck`: `config { effects: [ … ], actors: [ … ] }`, the one value of one environment, written as the fields
/// of a record literal after the word `config`. It has no module header.
/// </summary>
public sealed class ConfigFile(SourceText file, Token keyword, Token open, IReadOnlyList<FieldInit> fields, Token close,
    Token endOfFile) : Node(file)
{
    public Token Keyword { get; } = keyword;

    public Token Open { get; } = open;

    /// <summary>Its fields, as the source writes them, in source order.</summary>
    public IReadOnlyList<FieldInit> Fields { get; } = fields;

    public Token Close { get; } = close;

    public Token EndOfFile { get; } = endOfFile;

    public override IEnumerable<object?> Parts() => [Keyword, Open, .. Fields, Close, EndOfFile];
}
