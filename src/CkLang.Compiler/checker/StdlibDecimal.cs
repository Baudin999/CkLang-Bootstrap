using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The one owner of what the stdlib's `Decimal` is to a fractional literal: the declaration found by its name, and the
/// places it counts. A `Decimal&lt;places: places&gt;` is a count of units of 10^-places in its representation. It is
/// found once, and handed on through <see cref="LanguageItems"/>. Everything else a decimal does the stdlib declares:
/// the type in Types.ck, and its operators and how it widens in Prelude.ck.
/// </summary>
public sealed class StdlibDecimal(HirDistinct? declared)
{
    /// <summary>The name of the stdlib's exact fractional number.</summary>
    public const string Name = "Decimal";

    /// <summary>The declaration of the stdlib's `Decimal`; null where the stdlib declares none.</summary>
    public HirDistinct? Declared => declared;

    /// <summary>The `Decimal` the stdlib <paramref name="stdlib"/> declares, found by its name.</summary>
    public static StdlibDecimal Of(StdlibTypes stdlib) => new(stdlib.Distinct(Name));

    /// <summary>Whether <paramref name="type"/> is the stdlib's `Decimal`, at a number of places or at a value parameter that stands for one.</summary>
    public bool Is(CkType type) => declared is not null && type is DistinctType named && named.Declaration == declared;

    /// <summary>The places of <paramref name="type"/> where it is the stdlib's `Decimal` at a number of places; else null.</summary>
    public Int128? Places(CkType? type)
    {
        if (declared is null)
        {
            return null;
        }

        if (type is DistinctType { Arguments: [ValueArgument { Number: { } places }] } named && named.Declaration == declared)
        {
            return places;
        }

        return null;
    }
}
