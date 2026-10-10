using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A field of a record or a variant, named in a literal. A variant written `Some&lt;T&gt;` holds one field, `value`, which its type parameter declares.</summary>
public sealed class FieldSymbol(HirRecordDecl record, string name, HirParameter declaration) : Symbol
{
    public HirRecordDecl Record { get; } = record;

    public string Name { get; } = name;

    /// <summary>The field's parameter, or the type parameter of a variant written `Some&lt;T&gt;`.</summary>
    public HirParameter Declaration { get; } = declaration;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitField(this);
}
