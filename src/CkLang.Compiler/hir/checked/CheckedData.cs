using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A data type whose variants all resolved, each a record named by its path, as in `Shape::Circle`, in source order,
/// which is the order of their tags.
/// </summary>
public sealed record CheckedData(DataType Type, HirData Declaration, IReadOnlyList<CheckedRecord> Variants) : ICheckedValueType
{
    CkType ICheckedValueType.Type => Type;

    /// <summary>The variant of this name, `Circle` of `Shape`, or null.</summary>
    public CheckedRecord? Variant(string name) => Variants.FirstOrDefault(variant => variant.Name == name);
}
