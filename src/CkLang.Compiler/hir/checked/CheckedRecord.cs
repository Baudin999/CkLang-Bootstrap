using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A record whose field types all resolved, in source order, which is the layout order: a record a program declares,
/// one instance of a generic one, or a variant of a data type, which <see cref="Declaration"/> declares.
/// </summary>
public sealed record CheckedRecord(RecordType Type, IHirRecord Declaration, IReadOnlyList<RecordField> Fields) : ICheckedValueType
{
    CkType ICheckedValueType.Type => Type;

    public RecordField? Field(string name) => Fields.FirstOrDefault(field => field.Name == name);

    /// <summary>The place of its field <paramref name="name"/> in the layout order, or null when it has no such field.</summary>
    public int? IndexOf(string name)
    {
        for (var index = 0; index < Fields.Count; index++)
        {
            if (Fields[index].Name == name)
            {
                return index;
            }
        }

        return null;
    }

    /// <summary>The name its declaration gives it, `Circle` of `Shape::Circle`.</summary>
    public string Name => Declaration.Name.Text;

    /// <summary>Whether it is a variant written `Some&lt;T&gt;`, whose one field is the value a call fills and a pattern binds in parentheses.</summary>
    public bool HoldsOneValue => Declaration is HirVariant { Fields: null, Head.Generics.Parameters: [_] };
}
