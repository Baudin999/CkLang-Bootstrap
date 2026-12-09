using System.Numerics;

namespace CkLang.Compiler.Foundation;

/// <summary>
/// The words every stage holds a known integer in, Int128s, which hold every value of every integer format and the
/// exact answer of most operations over them: a product of two words may lie past them, so an exact answer is a big
/// integer until it is read back as a word.
/// </summary>
public static class Words
{
    private static readonly BigInteger Least = Int128.MinValue;
    private static readonly BigInteger Greatest = Int128.MaxValue;

    /// <summary>Whether <paramref name="value"/> lies in a word, so reading it as one keeps it whole.</summary>
    public static bool Hold(BigInteger value) => value >= Least && value <= Greatest;
}
