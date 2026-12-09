namespace CkLang.Compiler.Ir;

/// <summary>
/// An object of static data at the label <see cref="Symbol"/>: <see cref="Size"/> bytes at an address that keeps
/// <see cref="Alignment"/>, every byte 0 except the <see cref="Runs"/>, which lie in order of offset and never overlap,
/// when the run starts. Only a state, an object whose <see cref="State"/> names it, is written as the run goes: it is
/// <see cref="Mutable"/>.
/// </summary>
public sealed record IrStatic(string Symbol, int Size, int Alignment, IReadOnlyList<IrStaticRun> Runs, string? State)
{
    /// <summary>Whether the run writes the object.</summary>
    public bool Mutable => State is not null;
}

/// <summary>The <see cref="Bytes"/> bytes at <see cref="Offset"/>, which hold <see cref="Value"/>, little-endian.</summary>
public readonly record struct IrStaticRun(int Offset, int Bytes, ulong Value);
