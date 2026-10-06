using CkLang.Compiler.Layout;

namespace CkLang.Compiler.Ir;

/// <summary>
/// A whole program: its functions, the one the crt's `ck_entry` calls, and the image. Function i's region is
/// <c>Image.Regions[i]</c>.
/// </summary>
public sealed record IrProgram(IReadOnlyList<IrFunction> Functions, string EntrySymbol, ImageLayout Image);
