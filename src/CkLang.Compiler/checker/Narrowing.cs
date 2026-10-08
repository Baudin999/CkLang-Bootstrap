using System.Collections.Immutable;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the tests around a scope rule out: for each subject, the cases it is known not to be. A subject is a guarded
/// type parameter, whose cases are its members, or the declaration of a value of a data type that never changes, whose
/// cases are its variants. A type arm and an `if t is i32` rule out every other member, and an else rules out the one
/// its `if` tested. A type parameter with one member left is that member: <see cref="Types"/> replaces it in every
/// value and every written type, so narrowing T and narrowing a data value are one table.
/// </summary>
public sealed record Narrowing(ImmutableDictionary<object, ImmutableHashSet<string>> Ruled, Substitution? Types)
{
    public static readonly Narrowing None = new(ImmutableDictionary<object, ImmutableHashSet<string>>.Empty, null);

    /// <summary>The cases <paramref name="subject"/> is known not to be.</summary>
    public IReadOnlySet<string> RuledOut(object subject) => Ruled.GetValueOrDefault(subject, ImmutableHashSet<string>.Empty);

    /// <summary>This narrowing with <paramref name="cases"/> of <paramref name="subject"/> ruled out too.</summary>
    public Narrowing RuleOut(object subject, IEnumerable<string> cases)
    {
        var ruled = Ruled.GetValueOrDefault(subject, ImmutableHashSet<string>.Empty).Union(cases);
        var left = subject is TypeParameter parameter ? parameter.Guard.Members.Where(member => !ruled.Contains(member.ToString())).ToList() : [];
        return new(Ruled.SetItem(subject, ruled), left is [var member] ? Substitution.With(Types, (TypeParameter)subject, member) : Types);
    }
}
