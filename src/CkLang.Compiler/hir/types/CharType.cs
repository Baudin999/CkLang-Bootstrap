namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `Char`, the class of Unicode scalar values: an integer in memory and none in the language. Floor.ckh declares it as a
/// leaf with a width and a signedness, the <see cref="Integer"/> at which Floor's integer leaves accept it. It
/// converts into an integer by a written `::&lt;T&gt;` and nothing converts into it.
/// </summary>
public sealed record CharType(IntegerType Integer) : CkType
{
    /// <summary>The last Unicode scalar value, U+10FFFF: the greatest value a Char has, though its leaf holds more.</summary>
    public const int LastScalar = 0x10FFFF;

    public bool Equals(CharType? other) => other is not null && other.Integer == Integer;

    public override int GetHashCode() => Integer.GetHashCode();

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitChar(this);

    protected override string Spelled(Func<CkType, string> part) => LanguageNames.Char;
}
