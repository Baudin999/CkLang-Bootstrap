using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks what builds a record: a record literal names a declared record and writes every field exactly once with a
/// value of its type. A variant of a data type is built the same way. It is named by its path, `Shape::Circle { r: 3 }`
/// or `Color::Red`, or by its bare name, `Circle { r: 3 }` or `Red`, where its data type is expected; without braces it
/// writes no field. A variant of a generic data type is reached through an instantiation, `Option&lt;Int&gt;::None`, and
/// one written `Some&lt;T&gt;` is also built by a call that fills its one field, `Option&lt;Int&gt;::Some(5)`, or `Some(5)`
/// where its data type is expected. `Option::Some(5)` takes T from the type of its argument, typed by itself, and
/// `ManyOption::Some { a: x, b: y, c: 3 }` each type parameter from the field it types bare. A variant takes the type of
/// its data type, and the checker writes which variant it builds. Each answers the record or variant built, whose
/// fields <see cref="Writes(HirExpression, CheckedRecord)"/> lists for the checker to fit. Which record, data type and
/// variant each name refers to, the resolver settled, and refused where it names none.
/// </summary>
public sealed class RecordLiterals(CheckerState state, TypeResolver resolver)
{
    /// <summary>
    /// `Person { … }`, or a variant by its path, as `ManyOption&lt;u8, Bool&gt;::Some { … }`, or `ManyOption::Some { … }`
    /// once <paramref name="inferred"/> gave its type arguments.
    /// </summary>
    public (CheckedRecord Built, CkType Type) Check(HirRecord literal, IReadOnlyList<CkType> inferred)
    {
        if (Bare(literal) is not { } name)
        {
            return Variant(literal, Path(literal.Name, inferred));
        }

        var symbol = Refuse.Resolved(literal.Name[0].Symbol.Value);
        var record = symbol is OpenVariantSymbol open ? open.Scoped : symbol;
        var declared = record is RecordSymbol ? state.Program.Records.Named(name.Text) ?? throw new ReportedRefusal()
            : throw Refuse.At(literal.Name[0].Span, name, $"no record named `{name.Text}` is declared", "Declare it with `record`, or check the name.",
                ErrorCodes.UnknownType);
        return (declared, declared.Type);
    }

    /// <summary>`Color::Red`, a variant named by its path; a path read as a value names nothing else yet.</summary>
    public (CheckedRecord Built, CkType Type) Check(HirPath path) => Variant(path, Path(path.Segments, []));

    /// <summary>The path by which <paramref name="call"/> builds a variant, as `Option&lt;Int&gt;::Some(5)` does, or null.</summary>
    public static IReadOnlyList<HirPathSegment>? Builds(HirCall call) =>
        Owner(call) is [var owner, _] path && owner.Symbol.Value is DataSymbol ? path : null;

    /// <summary>
    /// The values that give the type arguments of a generic data type its path names without them, one per type
    /// parameter, each to be typed by itself: the argument of `Option::Some(9)`, or in
    /// `ManyOption::Some { a: x, b: y, c: 3 }` the field each type parameter types bare. Empty when the path writes
    /// its type arguments or names no generic data type. A type parameter no written field gives is refused.
    /// </summary>
    public static IReadOnlyList<HirExpression> Inferring(HirExpression literal)
    {
        if (Owner(literal) is not [{ Arguments: null } owner, var member] || Generic(owner) is not { } generic
            || member.Symbol.Value is not VariantSymbol { Variant: var variant })
        {
            return [];
        }

        var gives = RecordDeclarations.Parameters(variant).ToList();
        var written = Written(literal);
        return [.. generic.Head.Generics!.Parameters.Select(parameter => gives
            .Where(given => given.Parameter == parameter)
            .Select(given => written.FirstOrDefault(value => value.Field == given.Field).Value)
            .FirstOrDefault(value => value is not null) ?? throw CannotInfer(owner, member))];
    }

    /// <summary>
    /// `Option&lt;Int&gt;::Some(5)` by the <paramref name="path"/> <see cref="Builds"/> found, or `Option::Some(5)` once
    /// <paramref name="inferred"/> gave its type argument.
    /// </summary>
    public (CheckedRecord Built, CkType Type) Check(HirCall call, IReadOnlyList<HirPathSegment> path, IReadOnlyList<CkType> inferred) =>
        Variant(call, Path(path, inferred));

    /// <summary>
    /// The variant of <paramref name="data"/> that <paramref name="literal"/> builds by its bare name, as `Red` or
    /// `Circle { r: 3 }` do where a value of their data type is expected, or null when it names none. A bare name
    /// that is also bound here is refused, since nothing in CkLang shadows; the variant's path names it alone.
    /// </summary>
    public CheckedRecord? Variant(HirExpression literal, CheckedData data)
    {
        if (Bare(literal) is not { } name || data.Variant(name.Text) is not { } variant)
        {
            return null;
        }

        if (((literal as HirCall)?.Callee ?? literal) is HirName { Symbol.Value: OpenVariantSymbol { Scoped: not null } } bound)
        {
            throw Refuse.At(bound,
                $"`{name.Text}` is both a variant of `{data.Type}` and a name bound here",
                $"Name the variant by its path, as in `{Syntax.Path(data.Type.Name, name.Text)}`, or rename the binding.",
                ErrorCodes.AmbiguousName);
        }

        if (literal is HirCall { Callee: HirName callee })
        {
            state.Write(callee.Builds, variant);
        }

        return Variant(literal, (data, variant)).Built;
    }

    /// <summary>The lone name of what a bare name builds, `Red`, `Circle { r: 3 }` or `Some(5)`; null for a path.</summary>
    private static Token? Bare(HirExpression literal) =>
        literal is HirName name ? name.Name
        : literal is HirRecord { Name: [{ Arguments: null } bare] } ? bare.Name
        : literal is HirCall { Callee: HirName callee } ? callee.Name : null;

    /// <summary>The path a variant literal or call names its variant by, or null for a bare name.</summary>
    private static IReadOnlyList<HirPathSegment>? Owner(HirExpression literal) =>
        literal is HirRecord { Name.Count: > 1 } record ? record.Name
        : literal is HirCall { Callee: HirPath path } ? path.Segments : null;

    /// <summary>
    /// Every field a literal writes, by name, with its value: a record literal's, or the field `value` that a call
    /// such as `Some(5)` fills with its one argument.
    /// </summary>
    private static IReadOnlyList<(string Field, HirExpression Value)> Written(HirExpression literal) =>
        literal is HirCall call
            ? call.Arguments is [var only] ? [(RecordDeclarations.ValueField, only)] : throw ArgumentCount(call)
            : [.. ((HirRecord)literal).Fields.Select(init => (init.Name.Text, init.Value))];

    /// <summary>The generic data type the first name of a path names, as `Option`, or null.</summary>
    private static HirData? Generic(HirPathSegment owner) => owner.Symbol.Value is DataSymbol { Data: { Head.Generics: not null } data } ? data : null;

    private (CheckedRecord Built, CkType Type) Variant(HirExpression built, (CheckedData Data, CheckedRecord Variant) found)
    {
        Write(built, found.Variant);
        return (found.Variant, found.Data.Type);
    }

    /// <summary>Writes the variant <paramref name="built"/>, a bare name, a path, a record literal or a call, builds.</summary>
    private void Write(HirExpression built, CheckedRecord variant)
    {
        var slot = built is HirName name ? name.Builds
            : built is HirPath path ? path.Builds
            : built is HirRecord record ? record.Builds
            : ((HirCall)built).Builds;
        state.Write(slot, variant);
    }

    /// <summary>
    /// The variant `Data::Variant` or `Data&lt;T&gt;::Variant` names, which the resolver settled. A generic data type
    /// named without type arguments takes them from <paramref name="inferred"/>, or is refused.
    /// </summary>
    private (CheckedData Data, CheckedRecord Variant) Path(IReadOnlyList<HirPathSegment> path, IReadOnlyList<CkType> inferred)
    {
        if (path is not [var owner, { Arguments: null } member] || Refuse.Resolved(member.Symbol.Value) is not VariantSymbol named)
        {
            throw new ReportedRefusal();
        }

        var data = Instance(owner, member, inferred) ?? state.Program.Records.NamedData(owner.Name.Text) ?? throw new ReportedRefusal();
        var variant = data.Variant(named.Variant.Name.Text) ?? throw new ReportedRefusal();
        return (data, variant);
    }

    /// <summary>
    /// The instantiation the first name of a path writes, `Option&lt;Int&gt;`, or the one a generic data type takes from
    /// the type its argument gave, as in `Option::Some(5)`; null for a name with neither, which names a data type alone.
    /// </summary>
    private CheckedData? Instance(HirPathSegment owner, HirPathSegment member, IReadOnlyList<CkType> inferred)
    {
        if (owner.Arguments is not null)
        {
            return state.Program.Records.DataOf(resolver.Resolve(owner)) ?? throw Refuse.At(owner.Span,
                $"`{Refuse.Text(owner.Span)}` is not a data type, so it has no variant `{member.Name.Text}`",
                "Only a data type has variants; reach one through its data type, as in `Option<Int>::None`.", ErrorCodes.NotData);
        }

        if (Generic(owner) is not { } generic)
        {
            return null;
        }

        return inferred.Count > 0 ? state.Program.Records.Find(resolver.Instance(generic, inferred)) : throw CannotInfer(owner, member);
    }

    private static DiagnosticException CannotInfer(HirPathSegment owner, HirPathSegment member) =>
        Refuse.At(owner.Span,
            $"nothing gives the type arguments of `{owner.Name.Text}` here, so `{owner.Name.Text}::{member.Name.Text}` has no type",
            $"Write them, as in `{owner.Name.Text}<Int>::{member.Name.Text}`, or name the variant bare where its type is known, as in `let o: {owner.Name.Text}<Int> = {member.Name.Text};`.",
            ErrorCodes.CannotInfer);

    /// <summary>
    /// Every field <paramref name="literal"/> writes, each value with the type of its field of <paramref name="declared"/>,
    /// in the order written; a literal without braces writes none, and a value that gave a type argument is typed
    /// already. A field it does not declare is refused when the walk reaches it, and a field left unwritten at the end of
    /// the walk.
    /// </summary>
    public IEnumerable<(HirExpression Value, CkType Type)> Writes(HirExpression literal, CheckedRecord declared)
    {
        var typed = Inferring(literal);
        return (literal is HirCall call ? Fills(call, declared) : Fields(literal, declared))
            .Where(write => !typed.Contains(write.Value));
    }

    /// <summary>The one value a call fills a variant written `Some&lt;T&gt;` with, its field `value`.</summary>
    private static IEnumerable<(HirExpression Value, CkType Type)> Fills(HirCall call, CheckedRecord declared)
    {
        VariantFields.RequireOneValue(declared, Refuse.Written(call.Callee));
        if (call.Arguments.Count != 1)
        {
            throw ArgumentCount(call);
        }

        return [(call.Arguments[0], declared.Fields[0].Type)];
    }

    private static DiagnosticException ArgumentCount(HirCall call) =>
        Refuse.At(call, $"a variant written `<T>` holds one value, and this call passes {call.Arguments.Count}",
            $"Pass its one value, as in `{Refuse.Text(call.Callee)}(5)`.", ErrorCodes.Arity);

    private static IEnumerable<(HirExpression Value, CkType Type)> Fields(HirExpression literal, CheckedRecord declared)
    {
        var written = new HashSet<string>(StringComparer.Ordinal);
        foreach (var init in (literal as HirRecord)?.Fields ?? [])
        {
            var field = VariantFields.Field(declared, init.Span, init.Name, written);
            yield return (init.Value, field.Type);
        }

        var missing = declared.Fields.FirstOrDefault(field => !written.Contains(field.Name));
        if (missing is not null)
        {
            throw Refuse.At(literal, $"this {declared.Type} does not write its field `{missing.Name}`", "A record literal writes every field.");
        }
    }
}
