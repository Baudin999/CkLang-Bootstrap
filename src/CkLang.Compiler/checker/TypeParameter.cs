using System.Diagnostics;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// `T` in `fn id&lt;T&gt;(t: T) -&gt; T`: a type parameter of a generic function, or of an impl, `impl&lt;T&gt;`, whose every
/// method takes it as its own, known by its function and its place in the function's generics, and made once per
/// function by <see cref="TypeResolver.Within"/>. The body is checked once, with T standing for every type a call may
/// give it. T gets nothing for free: an unguarded T is held, passed and returned and nothing else, except inside a test
/// that proves a trait of it, `if t is Area` or an arm's `where T is Area`, which each specialisation decides. Its <see cref="Guard"/> gives T what it names, in one of three forms. `where T is i32 or
/// i64` makes T the union of its members, and a call may pin T to a member alone; the body still narrows a T with a
/// `match` before it uses it as a member. `where T is Area and Sides` gives T each method of its traits, and a call
/// may pin T only to a type the coherence table holds an impl of each at. `where T is Area or Sides` admits a type
/// with an impl of at least one, and gives T a trait's methods only where an arm or a test proves it. `where T is List`
/// admits every list and gives T what every list has: a `for` iterates it, and its element is the type parameter
/// <see cref="ListType.ElementOf"/> makes, which gets nothing for free. A `match` narrows T to one instance before the body uses
/// anything only an instance has. Each call pins T to the type its arguments have, and lowering specialises the body to
/// that type.
/// </summary>
public sealed record TypeParameter(Item Owner, int Index, int Arity, string Name, TypeGuard Guard) : CkType
{
    /// <summary>How a message names <see cref="Owner"/>: a function by its name, the key of an impl as it is written.</summary>
    public string OwnerName => Owner is ImplDecl impl ? impl.File.Slice(impl.Trait.Span) : ((FnDecl)Owner).Name.Text;

    /// <summary>
    /// Whether this type parameter is the element of the type parameter of its <see cref="Owner"/> and
    /// <see cref="Index"/>, guarded by the bare `List`: each specialisation makes it the element of the list that one
    /// stands for.
    /// </summary>
    public bool IsElement { get; init; }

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
        var named = string.Join(" or ", lacking.Select(trait => $"`{trait.Name.Text}<{pinned}>`"));
        return new DiagnosticException(argument.File, argument.Span,
            lacking.Count == 0
                ? $"this argument pins `{this}` to {pinned}, but `{OwnerName}` takes `{this}` as {Guard.Written}"
                : $"this argument pins `{this}` to {pinned}, which has no impl {named}, and `{OwnerName}` takes `{this}` as {Guard.Written}",
            Guard.Accept(new Pass(this, argument, pinned, lacking)), code: ErrorCodes.Mismatch);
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
                .Select(candidate => Bare(declared, candidate, 0) ? (declared, candidate) : throw new DiagnosticException(receiver.File, receiver.Span,
                    $"`{receiver.File.Slice(receiver.Span)}` is a `{parameter}`, which is {parameter.Guard.Written}, and `{declared.Name.Text}::{method}` takes no `{declared.Generics!.Parameters[0].Name.Text}` first, so `{receiver.File.Slice(receiver.Span)}` cannot reach its impl",
                    $"Declare `{method}` with the trait's type parameter first, as in `fn {method}(value: {declared.Generics!.Parameters[0].Name.Text}, …)`.")))];

    /// <summary>
    /// Whether the parameter of <paramref name="method"/> at <paramref name="index"/> is declared the one type parameter
    /// of <paramref name="trait"/>, bare.
    /// </summary>
    public static bool Bare(TraitDecl trait, FnDecl method, int index) =>
        method.Signature.Parameters.Parameters.ElementAtOrDefault(index)?.Type is { Arguments: null, Function: null } type
        && type.Name.Text == trait.Generics!.Parameters[0].Name.Text;

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitParameter(this);

    public override string ToString() => IsElement ? $"element of {Name}" : Name;

    /// <summary>
    /// The type parameter <paramref name="type"/> is when a `match` tests which type it is: its guard lists its members,
    /// or is a bare generic, `List` or `Option`, whose instances an arm names one at a time; else null.
    /// </summary>
    public static TypeParameter? Guarding(CkType type) =>
        type is TypeParameter parameter && parameter.Guard.Accept(ByType.Instance) ? parameter : null;

    /// <summary>
    /// The type parameter <paramref name="type"/> is when an arm or a test may prove its traits: a guard joins its traits
    /// with `or`, or it is unguarded, and gets a trait only where a test of it holds; else null.
    /// </summary>
    public static TypeParameter? Choosing(CkType type) => type is TypeParameter { Guard: EitherGuard or NoGuard } parameter ? parameter : null;

    /// <summary>
    /// The type parameter <paramref name="type"/> is when an arm or an `is` test tests its type, a union of members or of
    /// traits, or the traits of an unguarded one, which each specialisation decides; else null.
    /// </summary>
    public static TypeParameter? Testing(CkType type) => Guarding(type) ?? Choosing(type);

    /// <summary>
    /// The refusal of <paramref name="missing"/>, an operator, a field or a method, on <paramref name="value"/> when
    /// its <paramref name="type"/> is a type parameter, which has only what its guard gives; else null, for the caller's own.
    /// </summary>
    public static DiagnosticException? Lacks(Expression value, CkType type, string missing)
    {
        if (type is not TypeParameter parameter)
        {
            return null;
        }

        var slice = value.File.Slice(value.Span);
        var (message, help) = parameter.IsElement
            ? ($"`{slice}` is an element of `{parameter.Name}`, which is {ListType.ListName}, and has {missing}: the element of a bare {ListType.ListName} gets nothing for free",
                $"Hold, pass and return it, or match `{parameter.Name}` on one instance first, as in `| {ListType.ListName}<i64, 8> => …`, where its element is i64.")
            : parameter.Guard.Accept(new Lack(parameter, slice, missing));
        return new DiagnosticException(value.File, value.Span, message, help);
    }

    /// <summary>Whether a `match` on a type parameter of each guard tests which type it is: a union's members, or a bare generic's instances.</summary>
    private sealed class ByType : ITypeGuardVisitor<bool>
    {
        public static readonly ByType Instance = new();

        public bool VisitNone(NoGuard none) => false;

        public bool VisitUnion(UnionGuard union) => true;

        public bool VisitGiving(GivingGuard giving) => false;

        public bool VisitEither(EitherGuard either) => false;

        public bool VisitInstances(InstancesGuard instances) => true;
    }

    /// <summary>
    /// The help of a refusal of a call that pins <paramref name="parameter"/> through <paramref name="argument"/> to
    /// <paramref name="pinned"/>, which lacks <paramref name="lacking"/>, by the guard of <paramref name="parameter"/>.
    /// </summary>
    private sealed class Pass(TypeParameter parameter, Expression argument, CkType pinned, IReadOnlyList<TraitDecl> lacking) : ITypeGuardVisitor<string>
    {
        public string VisitNone(NoGuard none) => throw new UnreachableException($"`{parameter}` is unguarded, which admits every type");

        public string VisitUnion(UnionGuard union) => $"Pass a value of {union.Written}.";

        public string VisitGiving(GivingGuard giving) => Traits(giving, giving.Written);

        public string VisitEither(EitherGuard either) => Traits(either, either.Traits[0].Name.Text);

        public string VisitInstances(InstancesGuard instances) =>
            instances.OfLists ? "Pass a list, as a `List<E, N>` or a `String<N>`." : $"Pass an instance of {instances.Generic}, as `{instances.Example}`.";

        /// <summary>The help for a guard of traits, whose arm proving it names <paramref name="arm"/>.</summary>
        private string Traits(TypeGuard guard, string arm)
        {
            var owner = parameter.OwnerName;
            var slice = argument.File.Slice(argument.Span);
            return Choosing(pinned) is not null
                ? $"Pass it where an arm or a test proves {guard.Written}, as in `match {slice} {{ | {arm} => {owner}({slice}) … }}`."
                : lacking.Count == 0 ? $"Guard `{pinned}` with {guard.Written} too, as `{owner}` does."
                : $"Write {string.Join(" or ", lacking.Select(trait => $"`impl {trait.Name.Text}<{pinned}>`"))}, or pass a value of a type that has one.";
        }
    }

    /// <summary>The message and the help of a refusal of <paramref name="missing"/> on <paramref name="slice"/>, a value of <paramref name="parameter"/>, by its guard.</summary>
    private sealed class Lack(TypeParameter parameter, string slice, string missing) : ITypeGuardVisitor<(string Message, string Help)>
    {
        public (string Message, string Help) VisitNone(NoGuard none) =>
            ($"`{slice}` is a `{parameter}`, an unguarded type parameter, which has {missing}: it gets nothing for free",
                $"Hold, pass and return a `{parameter}`, or guard it, as in `where {parameter} is i32 or i64`, and match on its type.");

        public (string Message, string Help) VisitUnion(UnionGuard union) =>
            ($"`{slice}` is a `{parameter}`, which is {union.Written} and has {missing} until a `match` narrows it",
                $"Match on its type, as in `match {slice} {{ | {union.Members[0]} => … }}`, and use it as that member in the arm.");

        public (string Message, string Help) VisitGiving(GivingGuard giving) =>
            ($"`{slice}` is a `{parameter}`, which is {giving.Written} and has {missing}: its guard gives the methods of {giving.Written} alone",
                $"Call a method {giving.Written} declares, or guard `{parameter}` with the trait that declares this one.");

        public (string Message, string Help) VisitEither(EitherGuard either) =>
            ($"`{slice}` is a `{parameter}`, which is {either.Written}, at least one of them, and has {missing} where no arm or test proves the trait that declares it",
                $"Match on its traits, as in `match {slice} {{ | {either.Traits[0].Name.Text} => … }}`, and call the trait's methods in the arm.");

        public (string Message, string Help) VisitInstances(InstancesGuard instances) =>
            ($"`{slice}` is a `{parameter}`, which is {instances.Generic} and has {missing} until a `match` narrows it to one instance",
                $"{(instances.OfLists ? "Iterate it with `for`, or match" : "Match")} on its type, as in `match {slice} {{ | {instances.Example} => … | _ => … }}`, and use it as that instance in the arm.");
    }
}
