using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// `T` in `fn id&lt;T&gt;(t: T) -&gt; T`: a type parameter of a generic function, known by its function and its place in
/// the function's generics, and made once per function by <see cref="TypeResolver.Within"/>. The body is checked once,
/// with T standing for every type a call may give it. T gets nothing for free: an unguarded T is held, passed and
/// returned and nothing else. Its <see cref="Guard"/> gives T what it names, in one of three forms. `where T is i32 or
/// i64` makes T the union of its members, and a call may pin T to a member alone; the body still narrows a T with a
/// `match` before it uses it as a member. `where T is Area and Sides` gives T each method of its traits, and a call
/// may pin T only to a type the coherence table holds an impl of each at. `where T is Area or Sides` admits a type
/// with an impl of at least one, and gives T a trait's methods only where an arm or a test proves it. `where T is List`
/// admits every list and gives T what every list has: a `for` iterates it, and its element is the type parameter
/// <see cref="ElementOf"/> makes, which gets nothing for free. A `match` narrows T to one instance before the body uses
/// anything only an instance has. Each call pins T to the type its arguments have, and lowering specialises the body to
/// that type.
/// </summary>
public sealed record TypeParameter(FnDecl Owner, int Index, string Name, TypeGuard Guard) : CkType
{
    /// <summary>
    /// Whether this type parameter is the element of the type parameter of its <see cref="Owner"/> and
    /// <see cref="Index"/>, guarded by the bare `List`: each specialisation makes it the element of the list that one
    /// stands for.
    /// </summary>
    public bool IsElement { get; private init; }

    /// <summary>
    /// The refusal of a call that pins this type parameter through <paramref name="argument"/> to
    /// <paramref name="pinned"/>, or null when its guard admits it: a member of a union, or a type parameter whose guard
    /// holds only members of it; a type <paramref name="roster"/> holds an impl of each of its traits at, of at least one
    /// for a union of traits, or a type parameter that has them where the call is read, which <paramref name="given"/>
    /// answers. An unguarded type parameter admits every type.
    /// </summary>
    public DiagnosticException? Refuses(Expression argument, CkType pinned, TraitRoster roster, Func<TypeParameter, IReadOnlyList<TraitDecl>> given)
    {
        var passed = pinned as TypeParameter;
        if (passed is not null ? Guard.Holds(passed.Guard, given(passed)) : Guard.Admits(pinned, roster))
        {
            return null;
        }

        IReadOnlyList<TraitDecl> lacking = passed is not null ? [] : Guard.Lacking(pinned, roster);

        var owner = Owner.Name.Text;
        var impls = Guard.IsChoice ? lacking : lacking.Take(1);
        var named = string.Join(" or ", impls.Select(trait => $"`{trait.Name.Text}<{pinned}>`"));
        var written = string.Join(" or ", impls.Select(trait => $"`impl {trait.Name.Text}<{pinned}>`"));
        return new DiagnosticException(argument.File, argument.Span,
            lacking.Count == 0
                ? $"this argument pins `{this}` to {pinned}, but `{owner}` takes `{this}` as {Guard.Written}"
                : $"this argument pins `{this}` to {pinned}, which has no impl {named}, and `{owner}` takes `{this}` as {Guard.Written}",
            Guard.IsUnion ? $"Pass a value of {Guard.Written}."
            : Guard.IsBareList ? $"Pass a list, as a `List<E, N>` or a `String<N>`."
            : passed is { Guard.IsChoice: true } ? $"Pass it where an arm or a test proves {Guard.Written}, as in `match {argument.File.Slice(argument.Span)} {{ | {(Guard.IsChoice ? Guard.Traits[0].Name.Text : Guard.Written)} => {owner}({argument.File.Slice(argument.Span)}) … }}`."
            : lacking.Count == 0 ? $"Guard `{pinned}` with {Guard.Written} too, as `{owner}` does."
            : $"Write {written}, or pass a value of a type that has one.", code: ErrorCodes.Mismatch);
    }

    /// <summary>
    /// Each method named <paramref name="method"/> that a trait of <paramref name="given"/>, the traits
    /// <paramref name="parameter"/> has where <paramref name="receiver"/> is read, declares, of the trait named
    /// <paramref name="trait"/> alone when it is not null, with that trait. A guard gives a method only when its first
    /// parameter is the trait's own type parameter, through which <paramref name="receiver"/> reaches the one impl at its
    /// concrete type.
    /// </summary>
    public static IReadOnlyList<(TraitDecl Trait, FnDecl Method)> Gives(Expression receiver, TypeParameter parameter, IReadOnlyList<TraitDecl> given,
        string? trait, string method) =>
        [.. given.Where(declared => trait is null || declared.Name.Text == trait)
            .SelectMany(declared => declared.Methods.Where(candidate => candidate.Name.Text == method)
                .Select(candidate => TakesFirst(declared, candidate) ? (declared, candidate) : throw new DiagnosticException(receiver.File, receiver.Span,
                    $"`{receiver.File.Slice(receiver.Span)}` is a `{parameter}`, which is {parameter.Guard.Written}, and `{declared.Name.Text}::{method}` takes no `{declared.Generics!.Parameters[0].Name.Text}` first, so `{receiver.File.Slice(receiver.Span)}` cannot reach its impl",
                    $"Declare `{method}` with the trait's type parameter first, as in `fn {method}(value: {declared.Generics!.Parameters[0].Name.Text}, …)`.")))];

    /// <summary>Whether the first parameter of <paramref name="method"/> is the one type parameter of <paramref name="trait"/>.</summary>
    private static bool TakesFirst(TraitDecl trait, FnDecl method) =>
        method.Signature.Parameters.Parameters.FirstOrDefault()?.Type is { Arguments: null, Function: null } first
        && first.Name.Text == trait.Generics!.Parameters[0].Name.Text;

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitParameter(this);

    public override string ToString() => IsElement ? $"element of {Name}" : Name;

    /// <summary>
    /// The element of a value of <paramref name="list"/>: a list's own, or of a type parameter guarded by the bare
    /// `List`, the unguarded type parameter that stands for each instance's element; null for any other type.
    /// </summary>
    public static CkType? ElementOf(CkType list) =>
        list is ListType sized ? sized.Element
        : list is TypeParameter { Guard.IsBareList: true } parameter ? parameter with { Guard = TypeGuard.None, IsElement = true }
        : null;

    /// <summary>
    /// The type parameter <paramref name="type"/> is when a `match` tests which type it is: its guard lists its members,
    /// or is the bare `List`, whose instances an arm names one at a time; else null.
    /// </summary>
    public static TypeParameter? Guarding(CkType type) =>
        type is TypeParameter parameter && (parameter.Guard.IsUnion || parameter.Guard.IsBareList) ? parameter : null;

    /// <summary>The type parameter <paramref name="type"/> is when a guard joins its traits with `or`, else null.</summary>
    public static TypeParameter? Choosing(CkType type) => type is TypeParameter { Guard.IsChoice: true } parameter ? parameter : null;

    /// <summary>
    /// The type parameter <paramref name="type"/> is when an arm or an `is` test tests its type, a union of members or of
    /// traits, which each specialisation decides; else null.
    /// </summary>
    public static TypeParameter? Testing(CkType type) => Guarding(type) ?? Choosing(type);

    /// <summary>
    /// The refusal of <paramref name="missing"/>, an operator, a field or a method, on <paramref name="value"/> when
    /// its <paramref name="type"/> is a type parameter, which has only what its guard gives; else null, for the caller's own.
    /// </summary>
    public static DiagnosticException? Lacks(Expression value, CkType type, string missing) =>
        type is not TypeParameter parameter ? null
        : parameter.IsElement
            ? new DiagnosticException(value.File, value.Span,
                $"`{value.File.Slice(value.Span)}` is an element of `{parameter.Name}`, which is {ListType.ListName}, and has {missing}: the element of a bare {ListType.ListName} gets nothing for free",
                $"Hold, pass and return it, or match `{parameter.Name}` on one instance first, as in `| {ListType.ListName}<i64, 8> => …`, where its element is i64.")
        : parameter.Guard.IsBareList
            ? new DiagnosticException(value.File, value.Span,
                $"`{value.File.Slice(value.Span)}` is a `{parameter}`, which is {ListType.ListName} and has {missing} until a `match` narrows it to one instance",
                $"Iterate it with `for`, or match on its type, as in `match {value.File.Slice(value.Span)} {{ | {ListType.ListName}<i64, 8> => … | _ => … }}`, and use it as that instance in the arm.")
        : parameter.Guard.IsUnion
            ? new DiagnosticException(value.File, value.Span,
                $"`{value.File.Slice(value.Span)}` is a `{parameter}`, which is {parameter.Guard.Written} and has {missing} until a `match` narrows it",
                $"Match on its type, as in `match {value.File.Slice(value.Span)} {{ | {parameter.Guard.Members[0]} => … }}`, and use it as that member in the arm.")
        : parameter.Guard.IsChoice
            ? new DiagnosticException(value.File, value.Span,
                $"`{value.File.Slice(value.Span)}` is a `{parameter}`, which is {parameter.Guard.Written}, at least one of them, and has {missing} where no arm or test proves the trait that declares it",
                $"Match on its traits, as in `match {value.File.Slice(value.Span)} {{ | {parameter.Guard.Traits[0].Name.Text} => … }}`, and call the trait's methods in the arm.")
        : parameter.Guard.Traits.Count > 0
            ? new DiagnosticException(value.File, value.Span,
                $"`{value.File.Slice(value.Span)}` is a `{parameter}`, which is {parameter.Guard.Written} and has {missing}: its guard gives the methods of {parameter.Guard.Written} alone",
                $"Call a method {parameter.Guard.Written} declares, or guard `{parameter}` with the trait that declares this one.")
            : new DiagnosticException(value.File, value.Span,
                $"`{value.File.Slice(value.Span)}` is a `{parameter}`, an unguarded type parameter, which has {missing}: it gets nothing for free",
                $"Hold, pass and return a `{parameter}`, or guard it, as in `where {parameter} is i32 or i64`, and match on its type.");
}
