namespace CkLang.Compiler.Mir;

/// <summary>
/// One local of a function's frame: the name the source gives it, or null for a temporary, and the offset of its word
/// from the frame's base, the layout layer's answer.
/// </summary>
public sealed record MirLocalDeclaration(string? Name, int Offset);
