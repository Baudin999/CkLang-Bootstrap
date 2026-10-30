using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`Int or NoPath`: a union of types, its first side and then each later side after its `or`.</summary>
public sealed class UnionTypeRef(SourceText file, TypeRef first, IReadOnlyList<(Token Or, TypeRef Side)> later) : TypeRef(file)
{
    public TypeRef First { get; } = first;

    public IReadOnlyList<(Token Or, TypeRef Side)> Later { get; } = later;

    /// <summary>Every side as written, the first among them.</summary>
    public IEnumerable<TypeRef> Sides => Later.Select(side => side.Side).Prepend(First);

    public override IEnumerable<object?> Parts() => [First, .. Later.SelectMany(side => new object?[] { side.Or, side.Side })];
}
