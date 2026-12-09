using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// What makes a call a door: its callee is the `from` a literal goes through into its type, which answers a value of
/// <see cref="Answers"/>. Where <see cref="Side"/> is null that is the value the literal stands for; else
/// <see cref="Answers"/> is a union whose case <see cref="Side"/> is that value and whose every other case is an error
/// that refuses the literal. The value goes into the call's destination when it is a word, and is written at
/// <see cref="Into"/> when it is stored in bytes.
/// </summary>
public sealed record MirDoor(TypeId Answers, int? Side, MirPlace? Into);
