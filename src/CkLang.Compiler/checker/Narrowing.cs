using System.Collections.Immutable;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the tests around a scope tell of its subjects. <see cref="Ruled"/> holds, for each subject, the cases it is
/// known not to be. A subject is a guarded type parameter, whose cases are its members, or the symbol of a value of a
/// data type that never changes, whose cases are its variants. A type arm and an `if t is i32` rule out every other
/// member, and an else rules out the one its `if` tested. A type parameter with one member left, or the one instance of
/// the bare `List` an arm or a test names, is that type: <see cref="Types"/> replaces it in every value and every
/// written type, so narrowing T and narrowing a data value are one table. <see cref="Under"/> holds each test of a type
/// parameter around the scope, which only a specialisation decides, and where a test on a union of traits holds, T has
/// each trait it names.
/// </summary>
public sealed record Narrowing(ImmutableDictionary<object, ImmutableHashSet<object>> Ruled, Substitution? Types,
    ImmutableList<TypeTest> Under)
{
    public static readonly Narrowing None = new(ImmutableDictionary<object, ImmutableHashSet<object>>.Empty, null, []);

    /// <summary>The cases <paramref name="subject"/> is known not to be.</summary>
    public IReadOnlySet<object> RuledOut(object subject) => Ruled.GetValueOrDefault(subject, ImmutableHashSet<object>.Empty);

    /// <summary>
    /// This narrowing with <paramref name="cases"/> of <paramref name="subject"/> ruled out too, and a type parameter
    /// known to be <paramref name="only"/> when an arm or a test names it.
    /// </summary>
    public Narrowing RuleOut(object subject, IEnumerable<object> cases, CkType? only)
    {
        var ruled = Ruled.GetValueOrDefault(subject, ImmutableHashSet<object>.Empty).Union(cases);
        List<CkType> left = only is { } named ? [named]
            : subject is TypeParameter { Guard: UnionGuard union } ? union.Members.Where(member => !ruled.Contains(member)).ToList() : [];
        return this with
        {
            Ruled = Ruled.SetItem(subject, ruled),
            Types = left is [var member] ? Substitution.With(Types, (TypeParameter)subject, member) : Types,
        };
    }

    /// <summary>This narrowing with <paramref name="test"/> around it too.</summary>
    public Narrowing Assume(TypeTest test) => this with { Under = Under.Add(test) };

    /// <summary>
    /// The traits <paramref name="parameter"/> has here: the ones its guard gives, with <paramref name="roster"/>, and the
    /// ones each test of it around that holds names in its narrower guard, which <paramref name="narrower"/> reads.
    /// </summary>
    public IReadOnlyList<HirTrait> Given(TypeParameter parameter, Func<HirNode, TypeGuard?> narrower, ITraitImpls roster) =>
        parameter.Guard.Given(Under.Where(test => test.Holds && test.Parameter == parameter && narrower(test.Test) is not null)
            .SelectMany(test => narrower(test.Test)!.Given([], roster)), roster);
}
