using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The patterns of one match's arms, read in order: what each names, what it binds, and what they cover together. A
/// pattern reads a variant back the way a literal builds it: `None`, `Some(v)` for one written `Some&lt;T&gt;`, or
/// `Some { a, b }`, which binds the fields it names and may leave others out, since reading loses nothing. Each may name
/// its variant by its path, as `Shape::Circle { r }`. A bare name is always a variant, so a misspelt one is refused, not
/// read as a binding. A binding writes its type: the subject's, `n: Shape`, binds the whole value and covers every
/// case, and a variant's, `sq: Square`, matches that variant and binds it as its record. `_` binds the whole value
/// and needs no type, since no code reads it.
/// <para>
/// A match covers every case: it names every variant of its data type, or ends with a binding of the whole value,
/// such as `| n: Shape =&gt;` or `| _ =&gt;`. A match on a number needs that binding, since proving its literals
/// complete waits for the integrity check. An arm that matches nothing the arms before it left is unreachable and
/// refused: one after a binding of the whole value, a variant or a number named twice, and a binding after every
/// variant.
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
    /// The names <paramref name="pattern"/>, which is no integer, binds, each with its type: a binding with its type,
    /// `_`, or the values of the variant it names, which it must name.
    /// </summary>
    public IReadOnlyList<(Parameter Binding, CkType Type)> Binds(MatchPattern pattern) =>
        pattern.Bare is { Type: { } type } binding ? Typed(pattern, binding, type)
        : pattern.Bare is { Discarded: true } discard ? Whole(pattern, discard)
        : Values(pattern, Named(pattern, Variant(pattern)));

    /// <summary>
    /// `n: Shape`, which binds the whole value, or `sq: Square`, which matches the variant its type names and binds it
    /// as its record. Any other type is refused, and so is a binding named like a variant, since nothing shadows.
    /// </summary>
    private IReadOnlyList<(Parameter Binding, CkType Type)> Typed(MatchPattern pattern, Parameter binding, TypeRef type)
    {
        if (data?.Variant(binding.Name.Text) is not null)
        {
            throw new DiagnosticException(binding.File, binding.Name.Span,
                $"`{binding.Name.Text}` is both a variant of `{subject}` and the name this arm binds",
                $"Name the binding apart from the variants, as in `| {binding.Name.Text.ToLowerInvariant()}: {type.Name.Text} =>`.",
                code: ErrorCodes.AmbiguousName);
        }

        if (type is { Arguments: null, Function: null } && data?.Variant(type.Name.Text) is { } variant)
        {
            return [(binding, Named(pattern, variant).Type)];
        }

        var written = resolver.ResolveStored(type);
        return written == subject ? Whole(pattern, binding) : throw new DiagnosticException(type.File, type.Span,
            $"this binding is {written}, but the match is on {subject}",
            $"Bind the whole value as `{subject}`{(data is null ? "" : ", or one variant by its name")}.",
            code: ErrorCodes.Mismatch);
    }

    /// <summary>The variant <paramref name="pattern"/> names by its path or bare, which the subject's data type declares.</summary>
    private CheckedRecord Variant(MatchPattern pattern)
    {
        var name = pattern.Name!;
        if (data is null)
        {
            throw new DiagnosticException(pattern.File, name.Span,
                $"this match is on {subject}, which is no data type, so it has no variant `{name.Text}`",
                $"Match a data type's variants, or bind the whole value with its type, as in `| n: {subject} =>`.",
                code: ErrorCodes.NotData);
        }

        var variant = data.Variant(name.Text) ?? throw Unknown(pattern, name, data);
        RequireThrough(pattern);
        return variant;
    }

    /// <summary>The refusal of a variant <paramref name="data"/> lacks, naming the one it most likely meant.</summary>
    private static DiagnosticException Unknown(MatchPattern pattern, Token name, CheckedData data)
    {
        var meant = Spelling.Closest(name.Text, data.Variants.Select(declared => declared.Declaration.Name.Text));
        return new DiagnosticException(pattern.File, name.Span,
            $"the data type `{data.Type}` has no variant `{name.Text}`{(meant is null ? "" : $"; did you mean `{meant}`?")}",
            pattern.Bare is null ? "Name a variant the data type declares."
                : $"Name a variant the data type declares, or bind the whole value with its type, as in `| n: {data.Type} =>`.",
            code: ErrorCodes.UnknownType);
    }

    /// <summary><paramref name="variant"/>, which <paramref name="pattern"/> names and no arm before it named.</summary>
    private CheckedRecord Named(MatchPattern pattern, CheckedRecord variant)
    {
        Reach(pattern);
        var name = variant.Declaration.Name.Text;
        if (!_variants.Add(name))
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                $"this arm is never reached: an arm before it already matches `{name}`",
                RemoveHelp, code: ErrorCodes.UnreachableArm);
        }

        return variants.Note(pattern, variant);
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

    /// <summary>A binding of the whole value, which leaves a case to match, and the one name it binds.</summary>
    private IReadOnlyList<(Parameter Binding, CkType Type)> Whole(MatchPattern pattern, Parameter binding)
    {
        Reach(pattern);
        if (data is not null && Missing().Count == 0)
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                $"this arm is never reached: the arms before it name every variant of `{subject}`",
                RemoveHelp, code: ErrorCodes.UnreachableArm);
        }

        _whole = pattern;
        return [(binding, subject)];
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
                $"End it with `| _ =>`, or with a binding such as `| n: {subject} =>`.", code: ErrorCodes.NotExhaustive);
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
    private static IReadOnlyList<(Parameter Binding, CkType Type)> Values(MatchPattern pattern, CheckedRecord variant)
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
