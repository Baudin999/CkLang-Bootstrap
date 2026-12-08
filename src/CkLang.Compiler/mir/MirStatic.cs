using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// An object of static data, which the program holds once and every function that reads it addresses: a constant
/// stored in bytes, a list or a record, which nothing writes, or a field of a mock's state, which is
/// <see cref="Mutable"/> and which the mock's functions write. Its address is fixed when the program is built, and it
/// takes no slot of any frame. <see cref="Value"/> is what it holds when the run starts; the lowering into LIR asks the
/// layout layer where each part lies. One <see cref="Apart"/>, an actor's state, lies on cache lines of its own, which no
/// other object shares, so no two actors ever share a line.
/// </summary>
public sealed record MirStatic(MirStaticValue Value, bool Mutable, bool Apart)
{
    /// <summary>The type of the object.</summary>
    public TypeId Type => Value.Type;
}
