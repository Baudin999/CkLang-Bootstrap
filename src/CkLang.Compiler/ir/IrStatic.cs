using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// An object of read-only static data at the label <see cref="Symbol"/>: <see cref="Size"/> bytes at an address that
/// keeps <see cref="Alignment"/>, every byte 0 except the <see cref="Runs"/>, which lie in order of offset and never
/// overlap.
/// </summary>
public sealed record IrStatic(string Symbol, int Size, int Alignment, IReadOnlyList<IrStaticRun> Runs);

/// <summary>A scalar of <see cref="Format"/> holding <see cref="Value"/>, stored little-endian at <see cref="Offset"/>.</summary>
public readonly record struct IrStaticRun(int Offset, IntegerFormat Format, ulong Value);
