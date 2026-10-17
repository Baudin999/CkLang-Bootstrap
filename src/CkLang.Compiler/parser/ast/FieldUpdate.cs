using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`{ age: 66, name: n }` after a write's `with`: the fields of the target it writes in place.</summary>
public sealed class FieldUpdate(SourceText file, Token open, IReadOnlyList<FieldInit> fields, Token close) : Node(file)
{
    public Token Open { get; } = open;

    public IReadOnlyList<FieldInit> Fields { get; } = fields;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Open, .. Fields, Close];
}
