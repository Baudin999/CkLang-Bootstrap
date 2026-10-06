using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser;

/// <summary>A declaration the stdlib reader took from a unit, named by the token a diagnostic points at.</summary>
public abstract record StdlibItem(SourceText File, Token Name);
