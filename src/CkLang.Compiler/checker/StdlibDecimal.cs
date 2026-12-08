using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The one owner of what the stdlib's `Decimal` is: the declaration found by its name, and what it counts. A
/// `Decimal&lt;places&gt;` is a count of units of 10^-places in its representation, so it knows its places and the factor
/// between its units at two places. A fractional literal reads it, and so does the rule that widens a coercion. It is
/// found once, and handed on through <see cref="LanguageItems"/>. Everything else a decimal does the stdlib declares:
/// the type in Types.ck and its operators in Prelude.ck.
/// </summary>
public sealed class StdlibDecimal(HirDistinct? declared)
{
    /// <summary>The name of the stdlib's exact fractional number.</summary>
    public const string Name = "Decimal";

    /// <summary>The declaration of the stdlib's `Decimal`; null where the stdlib declares none.</summary>
    public HirDistinct? Declared => declared;

    /// <summary>The `Decimal` the stdlib <paramref name="stdlib"/> declares, found by its name.</summary>
    public static StdlibDecimal Of(StdlibTypes stdlib) => new(stdlib.Distinct(Name));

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

    /// <summary>Whether <paramref name="type"/> is the stdlib's `Decimal` at a number of places, known or a parameter.</summary>
    public bool Is(CkType type)
    {
        if (declared is null)
        {
            return false;
        }

        if (type is not DistinctType { Arguments: [_] } named)
        {
            return false;
        }

        return named.Declaration == declared;
    }

    /// <summary>
    /// The factor 10^(q - p) by which the units of a `Decimal&lt;p&gt;` become those of a `Decimal&lt;q&gt;`, q at least p;
    /// null where a place count is a parameter, which only an instance of the function knows. It stops as soon as the
    /// factor passes <paramref name="most"/>, the greatest count of units its representation holds, and answers one
    /// more, so no count of places makes it loop long or wrap.
    /// </summary>
    public static Int128? Factor(DistinctType from, DistinctType into, Int128 most)
    {
        if (from.Arguments[0] is not ValueArgument { Number: { } places } || into.Arguments[0] is not ValueArgument { Number: { } more })
        {
            return null;
        }

        var factor = Int128.One;
        for (var step = places; step < more; step++)
        {
            factor *= 10;
            if (factor > most)
            {
                return most + 1;
            }
        }

        return factor;
    }
}
