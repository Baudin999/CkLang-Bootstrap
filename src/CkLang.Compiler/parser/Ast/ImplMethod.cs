using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`fn add(a: i64, b: i64) -> i64 = Floor::iadd::&lt;i64&gt;(a, b)`: an impl's method, its body one call.</summary>
public sealed class ImplMethod(SourceText file, FnSignature signature, Token equalsSign, CallBody body) : Node(file)
{
    public FnSignature Signature { get; } = signature;

    public Token EqualsSign { get; } = equalsSign;

    public CallBody Body { get; } = body;

    public override IEnumerable<object?> Parts() => [Signature, EqualsSign, Body];
}
