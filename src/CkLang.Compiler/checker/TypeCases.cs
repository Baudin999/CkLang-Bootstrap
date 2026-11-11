using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The one owner of the cases a type has, which the arms of a match name to cover it and which a test around it rules
/// out: each variant of a data type, each side of a union, Bool's two values, or a record's one case, its fields; and,
/// for <paramref name="subject"/>, the type matched, each member of its guard or each trait of its union of traits,
/// named alone.
/// </summary>
public sealed class TypeCases(RecordSet records, CkType subject)
{
    private readonly TypeParameter? _guard = TypeParameter.Guarding(subject);
    private readonly EitherGuard? _choice = TypeParameter.Choosing(subject)?.Guard as EitherGuard;

    /// <summary>The cases of the subject itself.</summary>
    public IReadOnlyList<TypeCase>? OfSubject() => Of(subject, top: true);

    /// <summary>
    /// The cases a value of <paramref name="type"/> has, <paramref name="top"/> when it is the subject, or a part inside
    /// it. Null for an open type, which only a binding of the whole value covers.
    /// </summary>
    public IReadOnlyList<TypeCase>? Of(CkType type, bool top)
    {
        if (top && _choice is { } choice)
        {
            return [.. choice.Traits.Select(trait => new TypeCase(trait.Head.Name.Text, []))];
        }

        if (top && _guard?.Guard is UnionGuard members)
        {
            return [.. members.Members.Select(member => new TypeCase(member, []))];
        }

        if (records.DataOf(type) is { } data)
        {
            return [.. data.Variants.Select(variant => new TypeCase(variant.Name, [.. variant.Fields.Select(field => field.Type)]))];
        }

        if (type is UnionType union)
        {
            return [.. union.Sides.Select(side => new TypeCase(side, [side]))];
        }

        if (type is BoolType)
        {
            return [new(Syntax.False, []), new(Syntax.True, [])];
        }

        if (records.RecordOf(type) is { } record)
        {
            return [new(record.Type, [.. record.Fields.Select(field => field.Type)])];
        }

        return null;
    }
}
