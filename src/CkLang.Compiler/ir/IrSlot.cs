namespace CkLang.Compiler.Ir;

/// <summary>One value in the frame of its function: slot i lies where that frame's layout puts slot i.</summary>
public readonly record struct IrSlot(int Index);
