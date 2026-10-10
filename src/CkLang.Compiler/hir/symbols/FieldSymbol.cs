using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A field of a record or a variant. A variant written `Some&lt;T&gt;` holds one field, `value`, which its type parameter
/// declares. The record's or the variant's symbol makes each of its fields once, and every name of a field points at it.
/// </summary>
public sealed class FieldSymbol : Symbol
{
    /// <summary>The one field of a variant written `Some&lt;T&gt;`, which its type parameter declares.</summary>
    public const string ValueField = "value";

    private FieldSymbol(IHirRecord record, string name, HirParameter declaration)
    {
        Record = record;
        Name = name;
        Declaration = declaration;
    }

    /// <summary>The record or the variant that declares it.</summary>
    public IHirRecord Record { get; }

    public string Name { get; }

    /// <summary>The field it declares, or the type parameter a variant written `Some&lt;T&gt;` lists, which declares `value`; either holds this symbol.</summary>
    public HirParameter Declaration { get; }

    /// <summary>The fields <paramref name="record"/> declares.</summary>
    public static IReadOnlyList<FieldSymbol> Of(HirRecordDecl record) => Declared(record, record.Fields);

    /// <summary>The fields of <paramref name="variant"/>: each it declares, or `value` of a variant written `Some&lt;T&gt;`.</summary>
    public static IReadOnlyList<FieldSymbol> Of(HirVariant variant) =>
        variant.Fields is { } fields ? Declared(variant, fields)
        : variant.Head.Generics is { Parameters: [var only] } ? [new FieldSymbol(variant, ValueField, only)]
        : [];

    private static FieldSymbol[] Declared(IHirRecord record, HirParameterList<HirFieldDecl> fields) =>
        [.. fields.Parameters.Select(field => new FieldSymbol(record, field.Name.Text, field))];

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitField(this);
}
