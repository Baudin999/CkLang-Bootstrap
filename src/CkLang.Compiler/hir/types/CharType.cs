namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `Char`, the class of Unicode scalar values: an integer in memory and none in the language. Floor.ckh declares it as a
/// leaf with a width and a signedness, the <see cref="Integer"/> at which Floor's integer leaves accept it. It
/// converts into an integer by a written `::&lt;T&gt;` and nothing converts into it.
/// </summary>
public sealed record CharType(IntegerType Integer) : CkType
{
    /// <summary>The Floor leaf that is the class of Unicode scalar values.</summary>
    public const string CharName = "Char";

    /// <summary>The last Unicode scalar value, U+10FFFF: the greatest value a Char has, though its leaf holds more.</summary>
    public const int LastScalar = 0x10FFFF;

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitChar(this);

    public override string ToString() => Written(CharName);
}
