namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A record a program declares.</summary>
public sealed class RecordSymbol(HirRecordDecl record) : Symbol
{
    public HirRecordDecl Record { get; } = record;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitRecord(this);
}
