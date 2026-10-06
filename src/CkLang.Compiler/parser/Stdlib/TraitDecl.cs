using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser;

/// <summary>`trait Add&lt;A, B, R&gt; { fn add(a: A, b: B) -> R }`, by its name and its methods' names.</summary>
public sealed record TraitDecl(SourceText File, Token Name, IReadOnlyList<Token> Methods) : StdlibItem(File, Name);
