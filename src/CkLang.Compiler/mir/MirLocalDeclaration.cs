using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// One local of a function: its type, and two labels for printing alone, the name the source gives it, or null for a
/// temporary, and its type as the source writes it, as `Int` for `i64`. A local of an integer type never holds a value
/// its type forbids; a temporary of the word, and a word that holds an address, take the word's type.
/// </summary>
public sealed record MirLocalDeclaration(TypeId Type, string? Name, string Written);
