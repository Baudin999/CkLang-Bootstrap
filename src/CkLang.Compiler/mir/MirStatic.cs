using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// An object of read-only static data: a constant stored in bytes, a list or a record, which the program holds once
/// and every function that reads the constant addresses. Its address is fixed when the program is built, and it takes
/// no slot of any frame. <see cref="Value"/> is what it holds; the lowering into LIR asks the layout layer where each
/// part lies.
/// </summary>
public sealed record MirStatic(MirStaticValue Value)
{
    /// <summary>The type of the object.</summary>
    public TypeId Type => Value.Type;
}
