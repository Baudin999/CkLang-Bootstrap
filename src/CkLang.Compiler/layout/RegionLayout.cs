namespace CkLang.Compiler.Layout;

/// <summary>
/// The one fixed region a function's values live in, in place of a stack frame. <see cref="Slots"/> keeps the order
/// lowering made them in, so slot i is <c>Slots[i]</c>; the named locals sit first and the temporaries from
/// <see cref="TemporariesOffset"/> on.
/// </summary>
public sealed record RegionLayout(string Function, int Size, int Alignment, IReadOnlyList<PlacedSlot> Slots,
    int TemporariesOffset) : TypeLayout(Size, Alignment);
