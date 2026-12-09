using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// An object of static data, which the program holds once and every function that reads it addresses: a constant
/// stored in bytes, a list or a record, which nothing writes, or a state, which the functions it belongs to write and
/// whose <see cref="State"/> names it, an actor or `Book::mock`. A state lies on cache lines of its own that no other
/// object shares, so no two states ever share a line. Its address is fixed when the program is built, and it takes no
/// slot of any frame. <see cref="Value"/> is what it holds when the run starts; the lowering into LIR asks the layout
/// layer where each part lies.
/// </summary>
public sealed record MirStatic(MirStaticValue Value, string? State)
{
    /// <summary>The type of the object.</summary>
    public TypeId Type => Value.Type;
}
