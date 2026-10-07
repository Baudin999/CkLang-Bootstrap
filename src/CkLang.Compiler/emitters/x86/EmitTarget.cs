namespace CkLang.Compiler.Emitters.X86;

/// <summary>Where one function's code goes: the writer of its assembly and the operands of its slots and places.</summary>
public sealed record EmitTarget(AsmWriter Writer, Addresses Addresses);
