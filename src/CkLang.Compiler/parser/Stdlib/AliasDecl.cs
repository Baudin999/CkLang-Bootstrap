using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Parser;

/// <summary>`type Int = i64`: a transparent alias, the same type under another name.</summary>
public sealed record AliasDecl(SourceText File, Token Name, TypeRef Target) : StdlibItem(File, Name);
