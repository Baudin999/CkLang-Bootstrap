using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Where a value stored in bytes lies, a list, a record or a data value or a scalar inside one: <see cref="Offset"/>
/// bytes from the start of <see cref="Local"/>, or from the address <see cref="Local"/> holds when
/// <see cref="Indirect"/>, plus <see cref="Stride"/> bytes for each count of the word <see cref="Index"/> holds when one
/// is given. A local is indirect when it is a word holding the address of bytes another frame stores, as a parameter or
/// a result passed by pointer is. Every offset and stride is an answer of the layout layer.
/// </summary>
public sealed record MirLocation(MirLocal Local, bool Indirect, int Offset, MirLocal? Index, int Stride)
{
    /// <summary>The whole of the bytes <paramref name="local"/> stores.</summary>
    public static MirLocation Stored(MirLocal local) => new(local, Indirect: false, 0, null, 0);

    /// <summary>The whole of the bytes at the address the word local <paramref name="pointer"/> holds.</summary>
    public static MirLocation Pointed(MirLocal pointer) => new(pointer, Indirect: true, 0, null, 0);

    /// <summary>The value that lies <paramref name="offset"/> bytes into this one.</summary>
    public MirLocation Inner(int offset) => this with { Offset = Offset + offset };

    /// <summary>The scalar of <paramref name="format"/> that lies <paramref name="offset"/> bytes into this one.</summary>
    public MirPlace Scalar(int offset, IntegerFormat format) => new(Inner(offset), format);
}
