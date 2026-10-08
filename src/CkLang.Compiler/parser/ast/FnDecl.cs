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

    /// <summary>The impl that writes this function as a method, or null for a function of its own.</summary>
    public ImplDecl? Impl { get; internal set; }

    /// <summary>The type parameters this function takes: its own, as `T` of `fn id&lt;T&gt;`, or its impl's, as `T` of `impl&lt;T&gt;`.</summary>
    public IReadOnlyList<Parameter> TypeParameters => Signature.Generics?.Parameters ?? Impl?.Generics?.Parameters ?? [];

    /// <summary>Whether this function takes a type parameter, which each call pins and each specialisation replaces.</summary>
    public bool IsGeneric => TypeParameters.Count > 0;

    public override void Accept(IItemVisitor visitor) => visitor.VisitFn(this);

    public override IEnumerable<object?> Parts() => [Signature, Body];
}
