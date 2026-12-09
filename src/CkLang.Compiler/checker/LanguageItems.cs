using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The stdlib's `Int`, `Bool`, `Char`, `byte`, `Unit` and `Decimal`, the types the language needs that no source names: found once, and
/// handed to the checker and every later layer through the checked program. The resolver already refused a stdlib that
/// declares none of them as an alias or a leaf.
/// </summary>
public sealed class LanguageItems
{
    private LanguageItems(IntegerType @int, CkType @bool, CkType @char, IntegerType @byte, UnitType unit, StdlibDecimal @decimal)
    {
        Decimal = @decimal;
        Int = @int;
        Bool = @bool;
        Char = @char;
        Byte = @byte;
        Unit = unit;
    }

    /// <summary>The type an integer literal takes, and a loop's counter, a list's slots and an index.</summary>
    public IntegerType Int { get; }

    /// <summary>The type a condition takes and a comparison answers.</summary>
    public CkType Bool { get; }

    /// <summary>The type a char literal takes.</summary>
    public CkType Char { get; }

    /// <summary>The element of a string, and of a string literal.</summary>
    public IntegerType Byte { get; }

    /// <summary>The type of the one value a block that ends without a value answers.</summary>
    public UnitType Unit { get; }

    /// <summary>The stdlib's `Decimal`, whose places a fractional literal counts.</summary>
    public StdlibDecimal Decimal { get; }

    /// <summary>
    /// The trait of the stdlib named <paramref name="name"/>, `Widen` or `Literal`, found once among the traits of
    /// <paramref name="stdlib"/> before any impl is held, so an impl of it is judged as one; null when the stdlib declares
    /// none.
    /// </summary>
    public static HirTrait? Trait(IEnumerable<HirFile> stdlib, string name) =>
        stdlib.SelectMany(unit => unit.Items).OfType<HirTrait>().FirstOrDefault(trait => trait.Head.Name.Text == name);

    /// <summary>
    /// The items <paramref name="resolver"/> finds in the stdlib. An `Int` that is no integer type, or a `Unit` that is
    /// no leaf of no bits, is refused at <paramref name="types"/>, the unit that declares them.
    /// </summary>
    public static LanguageItems Of(TypeResolver resolver, HirFile types, ErrorSink sink)
    {
        if (resolver.Required(LanguageNames.Int) is not IntegerType integer)
        {
            throw Refuse.At(sink, types.Module.Span, types.Module.Name, $"the stdlib's `{LanguageNames.Int}` is not an integer type",
                $"Declare `{LanguageNames.Int}` as an alias of an integer leaf.", ErrorCodes.LanguageItemOfAnotherKind);
        }

        if (resolver.Required(LanguageNames.Unit) is not UnitType unit)
        {
            throw Refuse.At(sink, types.Module.Span, types.Module.Name, $"the stdlib's `{LanguageNames.Unit}` is not a leaf of no bits",
                $"Declare `{LanguageNames.Unit}` as a leaf with `size: 0`.", ErrorCodes.LanguageItemOfAnotherKind);
        }

        if (resolver.Required(LanguageNames.Byte) is not IntegerType octet)
        {
            throw Refuse.At(sink, types.Module.Span, types.Module.Name, $"the stdlib's `{LanguageNames.Byte}` is not an integer type",
                $"Declare `{LanguageNames.Byte}` as an integer leaf.", ErrorCodes.LanguageItemOfAnotherKind);
        }

        var truth = resolver.Required(LanguageNames.Bool);
        var character = resolver.Required(LanguageNames.Char);
        return new LanguageItems(integer, truth, character, octet, unit, StdlibDecimal.Of(resolver.Stdlib));
    }
}
