using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// One local of a function: its type, and two labels for printing alone, the name the source gives it, or null for a
/// temporary, and its type as the source writes it, as `Int` for `i64`. A local of an integer type never holds a value
/// its type forbids: a value before its fit check lies in a temporary of the type that holds it, and a word that holds an
/// address takes the address type. Its source is the place it was made for: the name a named local's declaration writes, so
/// no two named locals share one, and the work a temporary holds a value of. A temporary a MIR pass makes has no work of
/// its own: it is <see cref="Lowered"/>, and its source is the node it was lowered from. Where its type is written is the
/// type its declaration writes for a named local that writes one, and its source for any other.
/// </summary>
public sealed record MirLocalDeclaration(TypeId Type, string? Name, string Written, SourceId Source, SourceId WrittenAt, bool Lowered);
