using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// What makes a call a door: its callee is the `from` a literal goes through into a newtype, which stores a value of the
/// union <see cref="Answers"/>, and the value the literal stands for is that union's case <see cref="Side"/>; every other
/// case is an error that refuses the literal.
/// </summary>
public sealed record MirDoor(TypeId Answers, int Side);
