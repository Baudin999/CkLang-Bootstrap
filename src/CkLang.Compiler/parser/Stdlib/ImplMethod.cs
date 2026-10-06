using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Parser;

/// <summary>
/// One method of an impl: its signature, and its body when that body is one Floor leaf. Any other body is stepped
/// over, and <see cref="Leaf"/> is null.
/// </summary>
public sealed record ImplMethod(Token Name, IReadOnlyList<(Token Name, TypeRef Type)> Parameters, TypeRef Returns, LeafCall? Leaf);
