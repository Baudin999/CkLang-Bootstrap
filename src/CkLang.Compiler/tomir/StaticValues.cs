using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The value a constant stored in bytes holds, worked out as the checker let it through: every part a literal, a
/// string, a list or a record of such parts, or the name of another constant, which is the value that constant holds. A
/// part coerced between a newtype and its representation is the part, in the same bytes.
/// </summary>
public sealed class StaticValues(FunctionState state, Frame frame)
{
    /// <summary>The value of <paramref name="value"/>, a value of <paramref name="type"/>, laid out as the type it is stored as.</summary>
    public MirStaticValue Of(HirExpression value, CkType type)
    {
        var bare = state.Bare(value);
        if (Named.Constant(bare) is { } constant)
        {
            return Of(constant.Value, type);
        }

        var stored = DistinctType.Stored(type);
        if (stored is ListType list)
        {
            return Elements(bare, list);
        }

        if (stored is DataType)
        {
            return Variant(bare, stored);
        }

        if (stored is RecordType record)
        {
            return Fields(bare, record);
        }

        return new MirStaticScalar(Literals.Of(bare, type), frame.Id(type));
    }

    private MirStaticData Variant(HirExpression value, CkType type)
    {
        if (state.Built(value) is not { Fields.Count: 0 } variant)
        {
            throw Unbuilt(value);
        }

        return new MirStaticData(state.Number(variant.Type), frame.Id(type));
    }

    private MirStaticList Elements(HirExpression value, ListType type)
    {
        IReadOnlyList<MirStaticValue> elements = value switch
        {
            HirList literal => [.. literal.Elements.Select(element => Of(element, type.Element))],
            HirString text => [.. state.Bytes(text).Select(each => new MirStaticScalar(each, frame.Id(type.Element)))],
            _ => throw Unbuilt(value),
        };
        return new MirStaticList(elements, frame.Id(type));
    }

    private MirStaticRecord Fields(HirExpression value, RecordType type)
    {
        if (value is not HirRecord literal)
        {
            throw Unbuilt(value);
        }

        var declared = state.RecordOf(type).Fields;
        var fields = new MirStaticValue[declared.Count];
        foreach (var field in literal.Fields)
        {
            var index = Index(declared, field.Name.Text);
            fields[index] = Of(field.Value, declared[index].Type);
        }

        return new MirStaticRecord(fields, frame.Id(type));
    }

    private static int Index(IReadOnlyList<RecordField> fields, string name)
    {
        for (var index = 0; index < fields.Count; index++)
        {
            if (fields[index].Name == name)
            {
                return index;
            }
        }

        throw new InvalidOperationException($"compiler bug: the checker let through the unknown field `{name}`");
    }

    private static InvalidOperationException Unbuilt(HirExpression value) =>
        new($"compiler bug: the checker let a constant through that holds {value.GetType().Name}, which is no literal");
}
