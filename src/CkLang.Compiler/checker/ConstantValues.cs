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
    /// literal that builds a variant of a data type is not: a data value is no static object.
    /// </summary>
    public static HirExpression? Unbuilt(HirExpression value, Func<HirExpression, CkType> typeOf)
    {
        if (Named.Constant(value) is not null)
        {
            return null;
        }

        if (value is HirInteger or HirFraction or HirChar or HirBool or HirString)
        {
            return null;
        }

        if (value is HirCoercion coercion && DistinctType.Alike(typeOf(coercion.Value), typeOf(coercion)))
        {
            return Unbuilt(coercion.Value, typeOf);
        }

        if (value is HirList list)
        {
            return list.Elements.Select(element => Unbuilt(element, typeOf)).FirstOrDefault(part => part is not null);
        }

        if (value is HirRecord record && typeOf(record) is RecordType)
        {
            return record.Fields.Select(field => Unbuilt(field.Value, typeOf)).FirstOrDefault(part => part is not null);
        }

        return value;
    }
}
