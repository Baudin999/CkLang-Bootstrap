using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// One local of a function's frame: the name the source gives it, or null for a temporary, the offset of its bytes
/// from the frame's base, the layout layer's answer, and the format of the integer it holds. A scalar local is one word;
/// a list lies in the bytes of its layout. A local of an integer type never holds a value its type forbids; a temporary
/// of the word, any other scalar and a value stored in bytes take the word's format.
/// </summary>
public sealed record MirLocalDeclaration(string? Name, int Offset, IntegerFormat Holds);
