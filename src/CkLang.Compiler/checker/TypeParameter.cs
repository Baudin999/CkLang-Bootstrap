using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// `T` in `fn id&lt;T&gt;(t: T) -&gt; T`: a type parameter of a generic function, known by its function and its place in
/// the function's generics, and made once per function by <see cref="TypeResolver.Within"/>. The body is checked once,
/// with T standing for every type a call may give it. T gets nothing for free: the body holds, passes and returns a T
/// and does nothing else with it. A guard, `where T is i32 or i64`, makes T the union of its <see cref="Members"/>, and
/// a call may pin T to a member alone; the body still narrows a T with a `match` before it uses it as a member. An
/// unguarded T has no members and admits every type. Each call pins T to the type its arguments have, and lowering
/// specialises the body to that type.
/// </summary>
public sealed record TypeParameter(FnDecl Owner, int Index, string Name, IReadOnlyList<CkType> Members) : CkType
{
    private const string Or = " or ";

    public bool Guarded => Members.Count > 0;

    /// <summary>
    /// Whether a call may pin this type parameter to <paramref name="type"/>: a member of its guard, or a type parameter
    /// whose guard holds only members of it. An unguarded type parameter admits every type.
    /// </summary>
    public bool Admits(CkType type) =>
        !Guarded || (type is TypeParameter other ? other.Guarded && other.Members.All(Members.Contains) : Members.Contains(type));

    /// <summary>Its guard as written, as `i32 or i64`.</summary>
    public string Union => string.Join(Or, Members);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitParameter(this);

    public override string ToString() => Name;

    /// <summary>The type parameter <paramref name="type"/> is when a guard lists its members, else null.</summary>
    public static TypeParameter? Guarding(CkType type) => type is TypeParameter { Guarded: true } parameter ? parameter : null;

    /// <summary>
    /// The refusal of <paramref name="missing"/>, an operator, a field or a method, on <paramref name="value"/> when
    /// its <paramref name="type"/> is a type parameter, which gets nothing for free; else null, for the caller's own.
    /// </summary>
    public static DiagnosticException? Lacks(Expression value, CkType type, string missing) =>
        type is not TypeParameter parameter ? null
        : parameter.Guarded
            ? new DiagnosticException(value.File, value.Span,
                $"`{value.File.Slice(value.Span)}` is a `{parameter}`, which is {parameter.Union} and has {missing} until a `match` narrows it",
                $"Match on its type, as in `match {value.File.Slice(value.Span)} {{ | {parameter.Members[0]} => … }}`, and use it as that member in the arm.")
            : new DiagnosticException(value.File, value.Span,
                $"`{value.File.Slice(value.Span)}` is a `{parameter}`, an unguarded type parameter, which has {missing}: it gets nothing for free",
                $"Hold, pass and return a `{parameter}`, or guard it, as in `where {parameter} is i32 or i64`, and match on its type.");
}
