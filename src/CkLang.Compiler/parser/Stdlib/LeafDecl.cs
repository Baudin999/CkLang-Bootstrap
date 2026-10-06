using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser;

/// <summary>`newtype i8 { size: 8, signed: true, float: false }`: a machine leaf and its attributes, by name.</summary>
public sealed record LeafDecl(SourceText File, Token Name, IReadOnlyDictionary<string, Token> Attributes)
    : StdlibItem(File, Name);
