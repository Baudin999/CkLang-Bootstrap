namespace CkLang.Compiler.Mir;

/// <summary>
/// One local of a function's frame: the name the source gives it, or null for a temporary, and the slot the layout layer
/// placed it in.
/// </summary>
public sealed record MirLocalDeclaration(string? Name, MirSlot Slot);
