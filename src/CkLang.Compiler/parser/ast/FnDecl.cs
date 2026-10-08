using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A function: its header and its body, a block or `= expression`. Without a body it is a Floor leaf of Floor.ckh, or a
/// method a trait declares and its impls write out.
/// </summary>
public sealed class FnDecl(SourceText file, FnSignature signature, FnBody? body) : Item(file)
{
    public FnSignature Signature { get; } = signature;

    public FnBody? Body { get; } = body;

    public Token Name => Signature.Name;

    public override void Accept(IItemVisitor visitor) => visitor.VisitFn(this);

    public override IEnumerable<object?> Parts() => [Signature, Body];
}
