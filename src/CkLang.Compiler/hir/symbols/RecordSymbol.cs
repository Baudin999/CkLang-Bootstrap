using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A record a program declares, with each of its fields.</summary>
public sealed class RecordSymbol(HirRecordDecl record) : Symbol
{
    public HirRecordDecl Record { get; } = record;

    public IReadOnlyList<FieldSymbol> Fields { get; } = FieldSymbol.Of(record);

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitRecord(this);
}
