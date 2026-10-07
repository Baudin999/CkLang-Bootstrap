using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The patterns of one match's arms, read in order: what each names, what it binds, and what they cover together. A
/// pattern reads a variant back the way a literal builds it: `None`, `Some(v)` for one written `Some&lt;T&gt;`, or
/// `Some { a, b }`, which binds the fields it names and may leave others out, since reading loses nothing. Each may name
/// its variant by its path, as `Shape::Circle { r }`. Any other bare name binds the whole value and covers every case.
/// <para>
/// A match covers every case: it names every variant of its data type, or ends with a binding of the whole value,
/// such as `| n =&gt;` or `| _ =&gt;`. A match on a number needs that binding, since proving its literals complete
/// waits for the integrity check. An arm that matches nothing the arms before it left is unreachable and refused: one
/// after a binding of the whole value, a variant or a number named twice, and a binding after every variant.
/// </para>
/// </summary>
public sealed class MatchPatterns(MatchExpression match, CkType subject, CheckedData? data, NodeTable<Node, CheckedRecord> variants,
    TypeResolver resolver)
{
    private const string Separator = ", ";
    private const string RemoveHelp = "Remove the arm; a match names each case once.";

    private readonly HashSet<string> _variants = new(StringComparer.Ordinal);
    private readonly HashSet<Int128> _values = [];
    private MatchPattern? _whole;

    /// <summary>
    /// The names <paramref name="pattern"/> binds in the variant it names, each with its field's type, or null when
    /// it names none. A pattern with values or a path names a variant, or is refused.
    /// </summary>
    public IReadOnlyList<(Parameter Binding, CkType Type)>? Variant(MatchPattern pattern)
    {
        var name = pattern.Name!;
        if (data?.Variant(name.Text) is not { } variant)
        {
            return pattern.Bare is not null ? null : throw (data is null
                ? new DiagnosticException(pattern.File, name.Span,
                    $"this match is on {subject}, which is no data type, so it has no variant `{name.Text}`",
                    "Match a data type's variants, or bind the whole value, as in `| n =>`.", code: ErrorCodes.NotData)
                : new DiagnosticException(pattern.File, name.Span, $"the data type `{data.Type}` has no variant `{name.Text}`",
                    "Name a variant the data type declares.", code: ErrorCodes.UnknownType));
        }

        RequireThrough(pattern);
        Reach(pattern);
        if (!_variants.Add(name.Text))
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                $"this arm is never reached: an arm before it already matches `{name.Text}`",
                RemoveHelp, code: ErrorCodes.UnreachableArm);
        }

        return Binds(pattern, variants.Note(pattern, variant));
    }

    /// <summary>
    /// Refuses a path that does not reach the variant <paramref name="pattern"/> names through the subject's data
    /// type: `Shape::Circle` on a Shape, or `Option&lt;Int&gt;::Some` or `Option::Some` on an `Option&lt;Int&gt;`, which
    /// takes the subject's type arguments as `Option::Some(5)` takes its value's. A variant named bare needs no path.
    /// </summary>
    private void RequireThrough(MatchPattern pattern)
    {
        if (pattern.Path is not { } path || path is [{ Arguments: null }])
        {
            return;
        }

        var through = path is [var owner, { Arguments: null }] && (owner.Arguments is null
            ? owner.Name.Text == data!.Declaration.Name.Text
            : resolver.Resolve(new TypeRef(owner.File, owner.Name, owner.Arguments)) == subject);
        if (!through)
        {
            throw new DiagnosticException(pattern.File, path[0].Span,
                $"this pattern names its variant through `{pattern.File.Slice(path[0].Span)}`, but the match is on `{subject}`",
                $"Name a variant of `{subject}` by its path through that type, or bare.", code: ErrorCodes.Mismatch);
        }
    }

    /// <summary>An integer, which no arm before it named.</summary>
    public void Literal(MatchPattern pattern, Int128 value)
    {
        Reach(pattern);
        if (!_values.Add(value))
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                $"this arm is never reached: an arm before it already matches {value}",
                RemoveHelp, code: ErrorCodes.UnreachableArm);
        }
    }

    /// <summary>A bare name that binds the whole value, which leaves a case to match, and the one name it binds.</summary>
    public IReadOnlyList<(Parameter Binding, CkType Type)> Whole(MatchPattern pattern)
    {
        Reach(pattern);
        if (data is not null && Missing().Count == 0)
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                $"this arm is never reached: the arms before it name every variant of `{subject}`",
                RemoveHelp, code: ErrorCodes.UnreachableArm);
        }

        _whole = pattern;
        return [(pattern.Bare!, subject)];
    }

    /// <summary>Refuses a match that leaves a case uncovered, naming the variants it misses.</summary>
    public void Complete()
    {
        if (_whole is not null)
        {
            return;
        }

        if (data is null)
        {
            throw new DiagnosticException(match.File, match.MatchWord.Span,
                $"this match on {subject} covers every value only when its last arm binds the whole value",
                "End it with `| _ =>`, or with a binding such as `| n =>`.", code: ErrorCodes.NotExhaustive);
        }

        var missing = Missing();
        if (missing.Count > 0)
        {
            throw new DiagnosticException(match.File, match.MatchWord.Span,
                $"this match on `{subject}` does not cover {string.Join(Separator, missing)}",
                "Write an arm for each variant it misses, or end it with `| _ =>`.", code: ErrorCodes.NotExhaustive);
        }
    }

    /// <summary>Each variant no arm names yet.</summary>
    private List<string> Missing() =>
        [.. data!.Variants.Select(variant => variant.Declaration.Name.Text).Where(name => !_variants.Contains(name))];

    /// <summary>Refuses <paramref name="pattern"/> after an arm that binds the whole value, which matches every value.</summary>
    private void Reach(MatchPattern pattern)
    {
        if (_whole is not null)
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                "this arm is never reached: the arm before it binds every value", RemoveHelp,
                code: ErrorCodes.UnreachableArm);
        }
    }

    /// <summary>
    /// Each name <paramref name="pattern"/> binds in <paramref name="variant"/>, with its field's type: the one value
    /// of `Some(v)`, which mirrors the call `Some(5)`, or each field `Some { a, b }` names.
    /// </summary>
    private static IReadOnlyList<(Parameter Binding, CkType Type)> Binds(MatchPattern pattern, CheckedRecord variant)
    {
        var values = pattern.Values?.Parameters ?? [];
        if (!pattern.Shorthand)
        {
            var named = new HashSet<string>(StringComparer.Ordinal);
            return [.. values.Select(value => (value, VariantFields.Field(variant, value, value.Name, named).Type))];
        }

        VariantFields.RequireOneValue(variant, pattern);
        return values.Count == 1 ? [(values[0], variant.Fields[0].Type)] : throw new DiagnosticException(pattern.File,
            pattern.Values!.Span, $"a variant written `<T>` holds one value, and this pattern binds {values.Count}",
            "Bind its one value, as in `Some(v)`.", code: ErrorCodes.Arity);
    }
}
