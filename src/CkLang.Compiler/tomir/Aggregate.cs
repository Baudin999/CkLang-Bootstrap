using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Where a list or a record lies inside a local that is no word: <paramref name="Offset"/> bytes from the start of
/// <paramref name="Local"/>, plus <paramref name="Stride"/> bytes for each count of the word <paramref name="Index"/> holds
/// when one is given. A value inside it lies at a further offset, which the layout layer answers.
/// </summary>
public sealed record Aggregate(MirLocal Local, int Offset, MirLocal? Index, int Stride)
{
    /// <summary>The whole of <paramref name="local"/>.</summary>
    public Aggregate(MirLocal local)
        : this(local, 0, null, 0)
    {
    }

    /// <summary>The list or record that lies <paramref name="offset"/> bytes into this one.</summary>
    public Aggregate Inner(int offset) => this with { Offset = Offset + offset };

    /// <summary>The scalar of <paramref name="format"/> that lies <paramref name="offset"/> bytes into this one.</summary>
    public MirPlace Scalar(int offset, IntegerFormat format) => new(Local, Offset + offset, Index, Stride, format);
}
