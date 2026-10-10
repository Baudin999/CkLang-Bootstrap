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

    private FieldSymbol(HirRecordDecl record, string name, HirParameter declaration)
    {
        Record = record;
        Name = name;
        Declaration = declaration;
    }

    public HirRecordDecl Record { get; }

    public string Name { get; }

    /// <summary>The field's parameter, or the type parameter of a variant written `Some&lt;T&gt;`.</summary>
    public HirParameter Declaration { get; }

    /// <summary>Whether a parameter of its own declares it, as `r` of `Circle { r: Int }`; `value` of a variant written `Some&lt;T&gt;` has none.</summary>
    public bool Declared => Record.Fields is not null;

    /// <summary>The fields of <paramref name="record"/>: each it declares, or `value` of a variant written `Some&lt;T&gt;`.</summary>
    public static IReadOnlyList<FieldSymbol> Of(HirRecordDecl record) =>
        record.Fields is { } fields ? [.. fields.Parameters.Select(field => new FieldSymbol(record, field.Name.Text, field))]
        : record.Head.Generics is { Parameters: [var only] } ? [new FieldSymbol(record, ValueField, only)]
        : [];

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitField(this);
}
