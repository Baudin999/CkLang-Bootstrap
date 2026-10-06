using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser;

/// <summary>
/// `operator infix + { precedence: 9, trait: Add&lt;A, B, R&gt; } (a: A, b: B) -> R = trait.add(a, b)`. The glyph is
/// spelled by <see cref="Glyph"/>, and <see cref="StdlibItem.Name"/> is its first token. An operator without a
/// `trait:` has neither trait nor method: its body is written out.
/// </summary>
public sealed record OperatorDecl(SourceText File, Token Name, string Glyph, bool Infix, int Precedence, Token? Trait, Token? Method)
    : StdlibItem(File, Name);
