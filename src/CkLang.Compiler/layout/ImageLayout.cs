namespace CkLang.Compiler.Layout;

/// <summary>
/// The application image: every function's region, laid out one after another and reserved whole at start. A value
/// is the image base plus a constant offset, and plus a scaled index inside a list.
/// </summary>
public sealed record ImageLayout(int Size, int Alignment, IReadOnlyList<PlacedRegion> Regions) : TypeLayout(Size, Alignment);
