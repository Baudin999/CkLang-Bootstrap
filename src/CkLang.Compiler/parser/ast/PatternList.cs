using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `(p)`, the pattern of the one value of a variant written `Some&lt;T&gt;`, or `{ a, b: p }`, fields matched by their
/// names, after the variant or the record a pattern names.
/// </summary>
public sealed class PatternList(SourceText file, Token open, IReadOnlyList<PatternField> fields, Token close) : Node(file)
{
    /// <summary>`(` or `{`, which tells a value from fields.</summary>
    public Token Open { get; } = open;

    public IReadOnlyList<PatternField> Fields { get; } = fields;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Open, .. Fields, Close];
}
