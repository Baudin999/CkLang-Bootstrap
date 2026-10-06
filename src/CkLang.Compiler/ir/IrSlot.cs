namespace CkLang.Compiler.Ir;

/// <summary>One 64-bit value slot in a function's frame. Locals and temporaries both live in slots.</summary>
public readonly record struct IrSlot(int Index);
