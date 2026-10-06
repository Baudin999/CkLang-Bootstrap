namespace CkLang.Compiler.Ir;

/// <summary>One value in its function's region. Slot i lies where the region layout puts slot i.</summary>
public readonly record struct IrSlot(int Index);
