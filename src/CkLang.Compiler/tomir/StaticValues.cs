using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The value a constant stored in bytes holds, worked out as the checker let it through: every part a literal, a
/// string, a list or a record of such parts, or the name of another constant, which is the value that constant holds.
/// </summary>
public sealed class StaticValues(FunctionState state, Frame frame)
{
    /// <summary>The value of <paramref name="value"/>, a value of <paramref name="type"/>.</summary>
    public MirStaticValue Of(HirExpression value, CkType type)
    {
        if (Named.Constant(value) is { } constant)
        {
            return Of(constant.Value, type);
        }

        if (type is ListType list)
        {
            return Elements(value, list);
        }

        if (type is RecordType record)
        {
            return Fields(value, record);
        }

        return new MirStaticScalar(Scalar(value, type), frame.Id(type));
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
            var index = declared.TakeWhile(each => each.Name != field.Name.Text).Count();
            fields[index] = Of(field.Value, declared[index].Type);
        }

        return new MirStaticRecord(fields, frame.Id(type));
    }

    /// <summary>The value of the literal <paramref name="value"/> as a scalar of <paramref name="type"/>: an integer, a Bool, a char, or a float's encoding.</summary>
    private Int128 Scalar(HirExpression value, CkType type)
    {
        return value switch
        {
            HirInteger integer => integer.Known,
            HirChar character => character.Value,
            HirBool truth => ConcreteBool.Truth(truth.Value),
            HirFraction fraction when type is FloatType => fraction.Known,
            HirFraction fraction => fraction.Units.Value ?? throw new InvalidOperationException($"the literal `{fraction.Literal.Text}` takes no decimal"),
            _ => throw Unbuilt(value),
        };
    }

    private static InvalidOperationException Unbuilt(HirExpression value) =>
        new($"compiler bug: the checker let a constant through that holds {value.GetType().Name}, which is no literal");
}
