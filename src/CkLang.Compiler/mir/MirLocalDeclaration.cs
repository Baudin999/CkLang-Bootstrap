namespace CkLang.Compiler.Mir;

/// <summary>
/// One local of a function's frame: the name the source gives it, or null for a temporary, and the offset of its bytes
/// from the frame's base, the layout layer's answer. A scalar local is one word; a list lies in the bytes of its layout.
/// </summary>
public sealed record MirLocalDeclaration(string? Name, int Offset);
