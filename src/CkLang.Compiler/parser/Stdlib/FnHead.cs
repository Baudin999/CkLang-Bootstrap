using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser;

/// <summary>A top-level `fn`, by its name. In Floor.ckh each one is a machine leaf.</summary>
public sealed record FnHead(SourceText File, Token Name) : StdlibItem(File, Name);
