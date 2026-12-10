using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What a constant of a list or a record may be built from. Its bytes lie in static data, written when the program is
/// built, so every part is a literal, a string, a list or a record of such parts, or the name of another constant; or
/// such a part coerced between a newtype and its representation, which changes no byte.
/// </summary>
public static class ConstantValues
{
    /// <summary>
    /// The first part of <paramref name="value"/> that is not built that way, or null when all of it is. A record
    /// literal that builds a variant of a data type is not, and neither is a variant with fields: a data value that
    /// holds anything is no static object, but a variant of no fields, `None`, is its tag alone.
    /// </summary>
    public static HirExpression? Unbuilt(HirExpression value, Func<HirExpression, CkType> typeOf, Func<HirExpression, CheckedRecord?> built)
    {
        var bare = DistinctType.Bare(value, typeOf);
        if (Named.Constant(bare) is not null)
        {
            return null;
        }

        if (bare is HirInteger or HirFraction or HirChar or HirBool or HirString)
        {
            return null;
        }

        if (bare is HirList list)
        {
            return list.Elements.Select(element => Unbuilt(element, typeOf, built)).FirstOrDefault(part => part is not null);
        }

        if (bare is HirRecord record && typeOf(record) is RecordType)
        {
            return record.Fields.Select(field => Unbuilt(field.Value, typeOf, built)).FirstOrDefault(part => part is not null);
        }

        if (typeOf(bare) is DataType && built(bare) is { Fields.Count: 0 })
        {
            return null;
        }

        return bare;
    }
}
