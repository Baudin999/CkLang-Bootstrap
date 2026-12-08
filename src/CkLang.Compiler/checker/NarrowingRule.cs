using System.Collections.Immutable;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The one narrowing rule: what a type test or a match arm narrows, and what a read of a narrowed value is. A guarded
/// type parameter, a data value or a union value whose value never changes is narrowed by the tests around it, in the
/// scopes <see cref="Scopes"/> holds. A read of a narrowed union answers the one side the tests leave it, and a field
/// read of a narrowed data value goes through the one variant they leave it.
/// </summary>
public sealed class NarrowingRule(CheckerState state)
{
    /// <summary>
    /// The type a read of <paramref name="symbol"/>, a local of <paramref name="type"/>, has here: the one side of a
    /// union the tests around leave it, as in the arm `| Int =&gt; r`, where r is the Int; else <paramref name="type"/>.
    /// </summary>
    public CkType Side(Symbol symbol, CkType type)
    {
        if (type is not UnionType union)
        {
            return type;
        }

        var fixedSymbol = Named.Fixed(symbol);
        if (fixedSymbol is null)
        {
            return type;
        }

        var ruledOut = state.Scopes.RuledOut(fixedSymbol);
        var left = union.Sides.Where(side => !ruledOut.Contains(side)).ToList();
        if (left is [var only])
        {
            return only;
        }

        return type;
    }

    /// <summary>
    /// The variant a field read of a data value goes through, written into the read for lowering: the one variant the
    /// tests around leave its name, which must be a parameter or a `let` without `mut`. Null when <paramref name="type"/>
    /// is no data type.
    /// </summary>
    public CheckedRecord? Through(HirField field, CkType type)
    {
        if (state.Program.Records.DataOf(type) is not { } data)
        {
            return null;
        }

        var target = Spans.Text(field.Target);
        var name = field.Name.Text;
        if (Narrows(field.Target, type) is not { } narrowing)
        {
            var why = $"`{target}` is no name a test narrows, so it may be any variant of {type} to read `{name}` from";
            if (Named.Mutable(Named.Of(field.Target, state.Phase)))
            {
                why = $"`{target}` is a `let mut`, which can change, so no test narrows it to one variant of {type} to read `{name}` from";
            }

            throw Refuse.At(state.Sink, field.Target, why,
                "Read the field from a parameter or a `let` without `mut` that a test narrows, or bind it in a `match` arm.",
                ErrorCodes.NotNarrowable);
        }

        var ruledOut = RuledOut(narrowing);
        var left = narrowing.Cases.Where(variant => !ruledOut.Contains(variant)).Cast<string>().ToList();
        if (left is [])
        {
            throw Refuse.At(state.Sink, field.Span,
                $"no variant of {type} is left here, since the tests around rule out every one, so `{target}.{name}` is never read",
                "Remove the read, or the test that rules out the variant it reads.", ErrorCodes.NoVariantLeft);
        }

        if (left is not [var only])
        {
            var holder = left.FirstOrDefault(variant => data.Variant(variant)!.Field(name) is not null) ?? left[0];
            throw Refuse.At(state.Sink, field.Span,
                $"`{target}` may be any of {string.Join(", ", left)} here, so `{name}` is read through no one variant",
                $"Read `{name}` after a test leaves one variant, as in `if {target} is {holder} {{ {target}.{name} }}`.",
                ErrorCodes.VariantNotNarrowed);
        }

        return state.Write(field.Through, data.Variant(only)!);
    }

    /// <summary>
    /// Narrows the subject of <paramref name="test"/> in the branch read now, where the test <paramref name="holds"/>
    /// or not, as the two arms `| P =&gt;` and `| _ =&gt;` after it narrow: `not` swaps them.
    /// </summary>
    public void Narrow(HirTypeTest test, bool holds)
    {
        var first = holds != test.Negated;
        if (Narrows(test.Subject, state.Program.TypeOf(test.Subject)) is { } narrowing)
        {
            if (first)
            {
                RuleOut(narrowing, [], test.Pattern);
            }
            else
            {
                RuleOut(narrowing, [state.Program.Case(test.Pattern)!], null);
            }
        }

        if (TypeParameter.Testing(state.Program.TypeOf(test.Subject)) is { } tested)
        {
            state.Scopes.Assume(new TypeTest(test.Pattern, tested, first));
        }
    }

    /// <summary>
    /// An arm rules out of its subject, in the scope read now, the cases the arms before it name,
    /// <paramref name="before"/>, and every other case when its pattern <paramref name="naming"/> names one, which a type
    /// parameter then is. A branch of `if s is P` is the two-arm case: its then is the arm `| P =&gt;`, and its else the
    /// `| _ =&gt;` after it.
    /// </summary>
    public void RuleOut((object Subject, IEnumerable<object> Cases) narrowing, IEnumerable<object> before, HirPattern? naming)
    {
        var ruled = before;
        var member = default(CkType?);
        if (naming is not null)
        {
            member = state.Program.Member(naming);
            var named = state.Program.Case(naming);
            if (named is not null)
            {
                ruled = before.Concat(narrowing.Cases.Where(other => !other.Equals(named)));
            }
        }

        state.Scopes.RuleOut(narrowing.Subject, ruled, member);
    }

    /// <summary>
    /// What a test or a match on <paramref name="subject"/> of <paramref name="type"/> narrows, with every case it has:
    /// a guarded type parameter, or the symbol of the name of a data value or a union value whose value never changes; null
    /// for anything else.
    /// </summary>
    public (object Subject, IEnumerable<object> Cases)? Narrows(HirExpression subject, CkType type)
    {
        object? narrowed = TypeParameter.Guarding(type);
        if (narrowed is null && (state.Program.Records.DataOf(type) is not null || type is UnionType))
        {
            narrowed = Named.Fixed(Named.Of(subject, state.Phase));
        }

        if (narrowed is null)
        {
            return null;
        }

        var cases = new TypeCases(state.Program.Records, type).OfSubject() ?? [];
        return (narrowed, cases.Select(each => each.Case));
    }

    /// <summary>The cases the tests around rule out of what <paramref name="narrowed"/> narrows, none where it is null.</summary>
    public IReadOnlySet<object> RuledOut((object Subject, IEnumerable<object> Cases)? narrowed)
    {
        if (narrowed is not { } narrowing)
        {
            return ImmutableHashSet<object>.Empty;
        }

        return state.Scopes.RuledOut(narrowing.Subject);
    }
}
