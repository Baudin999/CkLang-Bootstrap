using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A function: `test` when it is a test, its header and its body, a block or `= expression`. Without a body it is a
/// Floor leaf of Floor.ckh, or a method a trait declares and its impls write out.
/// </summary>
public sealed class FnDecl(SourceText file, Token? test, FnSignature signature, FnBody? body) : Item(file)
{
    /// <summary>`test` before `fn`, or null for a function that is no test.</summary>
    public Token? Test { get; } = test;

    public FnSignature Signature { get; } = signature;

    public FnBody? Body { get; } = body;

    public Token Name => Signature.Name;

    public override void Accept(IItemVisitor visitor) => visitor.VisitFn(this);

    public override IEnumerable<object?> Parts() => [Test, Signature, Body];
}
