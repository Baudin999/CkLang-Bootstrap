using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `Fn(Int) -&gt; Bool`, the type of a lambda: the type of each parameter, and the type it answers. Only a function's
/// parameter has it, and only a lambda, a function by its name or another such parameter is passed to it, so it is
/// never stored and has no layout.
/// </summary>
public sealed record FnType(IReadOnlyList<CkType> Parameters, CkType Result) : CkType
{
    private const string Separator = ", ";

    public bool Equals(FnType? other) => other is not null && other.Parameters.SequenceEqual(Parameters) && other.Result == Result;

    public override int GetHashCode() => HashCode.Combine(Parameters.Count, Result);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitFn(this);

    protected override string Spelled(Func<CkType, string> part) =>
        $"{Syntax.FnType}({string.Join(Separator, Parameters.Select(part))}) {Syntax.Arrow} {part(Result)}";
}
