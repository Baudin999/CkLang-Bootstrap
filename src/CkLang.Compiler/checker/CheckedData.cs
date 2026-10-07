using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// A data type whose variants all resolved, each a record named by its path, as in `Shape::Circle`, in source order,
/// which is the order of their tags.
/// </summary>
public sealed record CheckedData(DataType Type, DataDecl Declaration, IReadOnlyList<CheckedRecord> Variants)
{
    /// <summary>The variant of this name, `Circle` of `Shape`, or null.</summary>
    public CheckedRecord? Variant(string name) => Variants.FirstOrDefault(variant => variant.Declaration.Name.Text == name);
}
