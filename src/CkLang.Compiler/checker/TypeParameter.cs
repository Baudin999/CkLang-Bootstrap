using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// `T` in `fn id&lt;T&gt;(t: T) -&gt; T`: a type parameter of a generic function, known by its function and its place in
/// the function's generics, and made once per function by <see cref="TypeResolver.Within"/>. The body is checked once,
/// with T standing for every type a call may give it. T gets nothing for free: an unguarded T is held, passed and
/// returned and nothing else. Its <see cref="Guard"/> gives T what it names, in one of two forms. `where T is i32 or
/// i64` makes T the union of its members, and a call may pin T to a member alone; the body still narrows a T with a
/// `match` before it uses it as a member. `where T is Area and Sides` gives T each method of its traits, and a call
/// may pin T only to a type the coherence table holds an impl of each at. Each call
/// pins T to the type its arguments have, and lowering specialises the body to that type.
/// </summary>
public sealed record TypeParameter(FnDecl Owner, int Index, string Name, TypeGuard Guard) : CkType
{
    /// <summary>
    /// The refusal of a call that pins this type parameter through <paramref name="argument"/> to
    /// <paramref name="pinned"/>, or null when its guard admits it: a member of a union, or a type parameter whose guard
    /// holds only members of it; a type with an impl of each of its traits, which <paramref name="implemented"/> asks the
    /// coherence table for, or a type parameter whose guard gives each of them. An unguarded type parameter admits every
    /// type.
    /// </summary>
    public DiagnosticException? Refuses(Expression argument, CkType pinned, Func<TraitDecl, bool> implemented)
    {
        var given = pinned as TypeParameter;
        var lacking = Guard.IsUnion || given is not null ? null : Guard.Traits.FirstOrDefault(trait => !implemented(trait));
        var admits = given is not null ? Guard.Holds(given.Guard) : Guard.IsUnion ? Guard.Members.Contains(pinned) : lacking is null;
        if (admits)
        {
            return null;
        }

        var owner = Owner.Name.Text;
        return new DiagnosticException(argument.File, argument.Span,
            lacking is null
                ? $"this argument pins `{this}` to {pinned}, but `{owner}` takes `{this}` as {Guard.Written}"
                : $"this argument pins `{this}` to {pinned}, which has no impl `{lacking.Name.Text}<{pinned}>`, and `{owner}` takes `{this}` as {Guard.Written}",
            Guard.IsUnion ? $"Pass a value of {Guard.Written}."
            : lacking is null ? $"Guard `{pinned}` with {Guard.Written} too, as `{owner}` does."
            : $"Write `impl {lacking.Name.Text}<{pinned}>`, or pass a value of a type that has one.", code: ErrorCodes.Mismatch);
    }

    /// <summary>
    /// Each method named <paramref name="method"/> that a trait of the guard of <paramref name="receives"/> declares, of
    /// the trait named <paramref name="trait"/> alone when it is not null, with that trait; none when
    /// <paramref name="receives"/> is no type parameter. A guard gives a method only when its first parameter is the
    /// trait's own type parameter, through which <paramref name="receiver"/> reaches the one impl at its concrete type.
    /// </summary>
    public static IReadOnlyList<(TraitDecl Trait, FnDecl Method)> Gives(Expression receiver, CkType receives, string? trait, string method) =>
        receives is not TypeParameter parameter ? []
        : [.. parameter.Guard.Traits.Where(given => trait is null || given.Name.Text == trait)
            .SelectMany(given => given.Methods.Where(declared => declared.Name.Text == method)
                .Select(declared => TakesFirst(given, declared) ? (given, declared) : throw new DiagnosticException(receiver.File, receiver.Span,
                    $"`{receiver.File.Slice(receiver.Span)}` is a `{parameter}`, which is {parameter.Guard.Written}, and `{given.Name.Text}::{method}` takes no `{given.Generics!.Parameters[0].Name.Text}` first, so `{receiver.File.Slice(receiver.Span)}` cannot reach its impl",
                    $"Declare `{method}` with the trait's type parameter first, as in `fn {method}(value: {given.Generics!.Parameters[0].Name.Text}, …)`.")))];

    /// <summary>Whether the first parameter of <paramref name="method"/> is the one type parameter of <paramref name="trait"/>.</summary>
    private static bool TakesFirst(TraitDecl trait, FnDecl method) =>
        method.Signature.Parameters.Parameters.FirstOrDefault()?.Type is { Arguments: null, Function: null } first
        && first.Name.Text == trait.Generics!.Parameters[0].Name.Text;

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitParameter(this);

    public override string ToString() => Name;

    /// <summary>The type parameter <paramref name="type"/> is when a guard lists its members, else null.</summary>
    public static TypeParameter? Guarding(CkType type) => type is TypeParameter { Guard.IsUnion: true } parameter ? parameter : null;

    /// <summary>
    /// The refusal of <paramref name="missing"/>, an operator, a field or a method, on <paramref name="value"/> when
    /// its <paramref name="type"/> is a type parameter, which has only what its guard gives; else null, for the caller's own.
    /// </summary>
    public static DiagnosticException? Lacks(Expression value, CkType type, string missing) =>
        type is not TypeParameter parameter ? null
        : parameter.Guard.IsUnion
            ? new DiagnosticException(value.File, value.Span,
                $"`{value.File.Slice(value.Span)}` is a `{parameter}`, which is {parameter.Guard.Written} and has {missing} until a `match` narrows it",
                $"Match on its type, as in `match {value.File.Slice(value.Span)} {{ | {parameter.Guard.Members[0]} => … }}`, and use it as that member in the arm.")
        : parameter.Guard.Traits.Count > 0
            ? new DiagnosticException(value.File, value.Span,
                $"`{value.File.Slice(value.Span)}` is a `{parameter}`, which is {parameter.Guard.Written} and has {missing}: its guard gives the methods of {parameter.Guard.Written} alone",
                $"Call a method {parameter.Guard.Written} declares, or guard `{parameter}` with the trait that declares this one.")
            : new DiagnosticException(value.File, value.Span,
                $"`{value.File.Slice(value.Span)}` is a `{parameter}`, an unguarded type parameter, which has {missing}: it gets nothing for free",
                $"Hold, pass and return a `{parameter}`, or guard it, as in `where {parameter} is i32 or i64`, and match on its type.");
}
