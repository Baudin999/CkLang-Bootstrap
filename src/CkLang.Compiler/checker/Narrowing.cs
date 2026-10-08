using System.Collections.Immutable;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the tests around a scope tell of its subjects, in two maps. The first holds, for each subject, the cases it is
/// known not to be. A subject is a guarded type parameter, whose cases are its members, or the declaration of a value
/// of a data type that never changes, whose cases are its variants. A type arm and an `if t is i32` rule out every
/// other member, and an else rules out the one its `if` tested. A type parameter with one member left is that member:
/// <see cref="Types"/> replaces it in every value and every written type, so narrowing T and narrowing a data value are
/// one table. The second holds, for each type parameter guarded by a union of traits, the traits an arm or a test
/// proves it has; proving a trait rules nothing out.
/// </summary>
public sealed record Narrowing(ImmutableDictionary<object, ImmutableHashSet<string>> Ruled, Substitution? Types,
    ImmutableDictionary<TypeParameter, ImmutableHashSet<TraitDecl>> Proved)
{
    public static readonly Narrowing None = new(ImmutableDictionary<object, ImmutableHashSet<string>>.Empty, null,
        ImmutableDictionary<TypeParameter, ImmutableHashSet<TraitDecl>>.Empty);

    /// <summary>The cases <paramref name="subject"/> is known not to be.</summary>
    public IReadOnlySet<string> RuledOut(object subject) => Ruled.GetValueOrDefault(subject, ImmutableHashSet<string>.Empty);

    /// <summary>This narrowing with <paramref name="cases"/> of <paramref name="subject"/> ruled out too.</summary>
    public Narrowing RuleOut(object subject, IEnumerable<string> cases)
    {
        var ruled = Ruled.GetValueOrDefault(subject, ImmutableHashSet<string>.Empty).Union(cases);
        var left = subject is TypeParameter parameter ? parameter.Guard.Members.Where(member => !ruled.Contains(member.ToString())).ToList() : [];
        return this with
        {
            Ruled = Ruled.SetItem(subject, ruled),
            Types = left is [var member] ? Substitution.With(Types, (TypeParameter)subject, member) : Types,
        };
    }

    /// <summary>The traits <paramref name="parameter"/> has here: the ones its guard gives, and the ones the tests around prove.</summary>
    public IReadOnlyList<TraitDecl> Given(TypeParameter parameter) =>
        parameter.Guard.Given(Proved.GetValueOrDefault(parameter, ImmutableHashSet<TraitDecl>.Empty));

    /// <summary>This narrowing with <paramref name="traits"/> proved of <paramref name="parameter"/> too.</summary>
    public Narrowing Prove(TypeParameter parameter, IEnumerable<TraitDecl> traits) =>
        this with { Proved = Proved.SetItem(parameter, Proved.GetValueOrDefault(parameter, ImmutableHashSet<TraitDecl>.Empty).Union(traits)) };
}
