using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Parser;

/// <summary>`Floor::iadd::&lt;i64&gt;(a, b)`: a call of one Floor leaf, at its type arguments, on plain names.</summary>
public sealed record LeafCall(Token Leaf, IReadOnlyList<TypeRef> TypeArguments, IReadOnlyList<Token> Arguments);
