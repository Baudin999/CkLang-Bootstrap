using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Parser;

/// <summary>`impl Add&lt;i64, i64, i64&gt; { ... }`: the trait it implements, its arguments and its methods.</summary>
public sealed record ImplDecl(SourceText File, Token Name, IReadOnlyList<TypeRef> Arguments, IReadOnlyList<ImplMethod> Methods)
    : StdlibItem(File, Name);
