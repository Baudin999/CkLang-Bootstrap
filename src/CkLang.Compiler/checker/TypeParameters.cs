using System.Diagnostics;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the checker refuses of a <see cref="TypeParameter"/>, which gets nothing for free but what its guard gives: a
/// call that pins it to a type its guard does not admit, and a field, an operator or a method its value lacks. A guarded
/// type parameter gives the methods of its traits, each reaching its impl through the trait's own type parameter.
/// </summary>
public static class TypeParameters
{
    /// <summary>
    /// The refusal of a call that pins <paramref name="parameter"/> through <paramref name="argument"/> to
    /// <paramref name="pinned"/>, or null when its guard admits it: a member of a union, or a type parameter whose guard
    /// holds only members of it; a type <paramref name="roster"/> holds an impl of each of its traits at, of at least one
    /// for a union of traits, or a type parameter that has them where the call is read, which <paramref name="given"/>
    /// answers. An unguarded type parameter admits every type.
    /// </summary>
    public static ReportedRefusal? Refuses(TypeParameter parameter, HirExpression argument, CkType pinned, ITraitImpls roster,
        Func<TypeParameter, IReadOnlyList<HirTrait>> given, ErrorSink sink)
    {
        var guard = parameter.Guard;
        var passed = pinned as TypeParameter;
        if (passed is not null ? guard.Holds(passed.Guard, given(passed)) : guard.Admits(pinned, roster))
        {
            return null;
        }

        IReadOnlyList<HirTrait> lacking = passed is not null ? [] : guard.Lacking(pinned, roster);
        var named = string.Join(" or ", lacking.Select(trait => $"`{trait.Head.Name.Text}<{pinned}>`"));
        return Refuse.At(sink, argument,
            lacking.Count == 0
                ? $"this argument pins `{parameter}` to {pinned}, but `{parameter.OwnerName}` takes `{parameter}` as {guard.Written}"
                : $"this argument pins `{parameter}` to {pinned}, which has no impl {named}, and `{parameter.OwnerName}` takes `{parameter}` as {guard.Written}",
            guard.Accept(new Pass(parameter, argument, pinned, lacking)), ErrorCodes.Mismatch);
    }

    /// <summary>
    /// Each method named <paramref name="method"/> that a trait of <paramref name="given"/>, the traits
    /// <paramref name="parameter"/> has where <paramref name="receiver"/> is read, declares, of the trait named
    /// <paramref name="trait"/> alone when it is not null, with that trait. A guard gives a method only when its first
    /// parameter is the trait's own type parameter, through which <paramref name="receiver"/> reaches the one impl at its
    /// concrete type.
    /// </summary>
    public static IReadOnlyList<(HirTrait Trait, HirFn Method)> Gives(HirExpression receiver, TypeParameter parameter, IReadOnlyList<HirTrait> given,
        HirTrait? trait, string method, ErrorSink sink) =>
        [.. given.Where(declared => trait is null || declared == trait)
            .SelectMany(declared => declared.Methods.Where(candidate => candidate.Name.Text == method)
                .Select(candidate => ResolvedCall.Bare(declared, candidate, 0) ? (declared, candidate) : throw Refuse.At(sink, receiver,
                    $"`{Refuse.Text(receiver)}` is a `{parameter}`, which is {parameter.Guard.Written}, and `{declared.Head.Name.Text}::{method}` takes no `{declared.Head.Generics!.Parameters[0].Name.Text}` first, so `{Refuse.Text(receiver)}` cannot reach its impl",
                    $"Declare `{method}` with the trait's type parameter first, as in `fn {method}(value: {declared.Head.Generics!.Parameters[0].Name.Text}, …)`.")))];

    /// <summary>
    /// The refusal of <paramref name="missing"/>, an operator, a field or a method, on <paramref name="value"/> when
    /// its <paramref name="type"/> is a type parameter, which has only what its guard gives; else null, for the caller's own.
    /// </summary>
    public static ReportedRefusal? Lacks(HirExpression value, CkType type, string missing, ErrorSink sink)
    {
        if (type is not TypeParameter parameter)
        {
            return null;
        }

        var slice = Refuse.Text(value);
        var (message, help) = parameter.IsElement
            ? ($"`{slice}` is an element of `{parameter.Name}`, which is {ListType.ListName}, and has {missing}: the element of a bare {ListType.ListName} gets nothing for free",
                $"Hold, pass and return it, or match `{parameter.Name}` on one instance first, as in `| {ListType.ListName}<i64, 8> => …`, where its element is i64.")
            : parameter.Guard.Accept(new Lack(parameter, slice, missing));
        return Refuse.At(sink, value, message, help);
    }

    /// <summary>
    /// The help of a refusal of a call that pins <paramref name="parameter"/> through <paramref name="argument"/> to
    /// <paramref name="pinned"/>, which lacks <paramref name="lacking"/>, by the guard of <paramref name="parameter"/>.
    /// </summary>
    private sealed class Pass(TypeParameter parameter, HirExpression argument, CkType pinned, IReadOnlyList<HirTrait> lacking) : ITypeGuardVisitor<string>
    {
        public string VisitNone(NoGuard none) => throw new UnreachableException($"`{parameter}` is unguarded, which admits every type");

        public string VisitUnion(UnionGuard union) => $"Pass a value of {union.Written}.";

        public string VisitGiving(GivingGuard giving) => Traits(giving, giving.Written);

        public string VisitEither(EitherGuard either) => Traits(either, either.Traits[0].Head.Name.Text);

        public string VisitInstances(InstancesGuard instances) =>
            instances.OfLists ? "Pass a list, as a `List<E, N>` or a `String<N>`." : $"Pass an instance of {instances.Generic}, as `{instances.Example}`.";

        /// <summary>The help for a guard of traits, whose arm proving it names <paramref name="arm"/>.</summary>
        private string Traits(TypeGuard guard, string arm)
        {
            var owner = parameter.OwnerName;
            var slice = Refuse.Text(argument);
            return TypeParameter.Choosing(pinned) is not null
                ? $"Pass it where an arm or a test proves {guard.Written}, as in `match {slice} {{ | {arm} => {owner}({slice}) … }}`."
                : lacking.Count == 0 ? $"Guard `{pinned}` with {guard.Written} too, as `{owner}` does."
                : $"Write {string.Join(" or ", lacking.Select(trait => $"`impl {trait.Head.Name.Text}<{pinned}>`"))}, or pass a value of a type that has one.";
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
                $"Match on its traits, as in `match {slice} {{ | {either.Traits[0].Head.Name.Text} => … }}`, and call the trait's methods in the arm.");

        public (string Message, string Help) VisitInstances(InstancesGuard instances) =>
            ($"`{slice}` is a `{parameter}`, which is {instances.Generic} and has {missing} until a `match` narrows it to one instance",
                $"{(instances.OfLists ? "Iterate it with `for`, or match" : "Match")} on its type, as in `match {slice} {{ | {instances.Example} => … | _ => … }}`, and use it as that instance in the arm.");
    }
}
