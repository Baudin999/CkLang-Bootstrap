using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// `T` in `fn id&lt;T&gt;(t: T) -&gt; T`: a type parameter of a generic function, known by its function and its place in
/// the function's generics. The body is checked once, with T standing for every type a call may give it. An unguarded
/// T gets nothing for free: the body holds, passes and returns a T and does nothing else with it. Each call pins T to
/// the type its arguments have, and lowering specialises the body to that type.
/// </summary>
public sealed record TypeParameter(FnDecl Owner, int Index, string Name) : CkType
{
    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitParameter(this);

    public override string ToString() => Name;
}
