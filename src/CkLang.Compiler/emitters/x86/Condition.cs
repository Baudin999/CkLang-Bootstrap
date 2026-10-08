namespace CkLang.Compiler.Emitters.X86;

/// <summary>The two instructions that read one condition of the flags: the `set` of its byte, and the jump on it.</summary>
public sealed record Condition(string Set, string Jump);
