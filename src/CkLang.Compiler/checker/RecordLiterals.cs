using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks what builds a record: a record literal names a declared record and writes every field exactly once with a
/// value of its type. A generic record, `Pair { first: 1, second: true }`, takes its type arguments from the instance
/// expected where it is written, or names them, `Pair&lt;u8, Int&gt; { first: 1, second: 2 }`. A variant of a data type
/// is built the same way. It is named by its path, `Shape::Circle { r: 3 }` or `Color::Red`, or by its bare name,
/// `Circle { r: 3 }` or `Red`, where its data type is expected; without braces it writes no field. A variant of a
/// generic data type is reached through an instantiation, `Option&lt;Int&gt;::None`, and
/// one written `Some&lt;T&gt;` is also built by a call that fills its one field, `Option&lt;Int&gt;::Some(5)`, or `Some(5)`
/// where its data type is expected. `Option::Some(5)` takes T from the type of its argument, typed by itself, and
/// `ManyOption::Some { a: x, b: y, c: 3 }` each type parameter from the field it types bare. A variant takes the type of
/// its data type, and the checker writes which variant it builds. Each answers the record or variant built, whose
/// fields <see cref="Writes(HirExpression, CheckedRecord)"/> lists for the checker to fit. Which record, data type and
/// variant each name refers to, the resolver settled, and refused where it names none.
/// </summary>
public sealed class RecordLiterals(CheckerState state, TypeResolver resolver)
{
    /// <summary>What a help writes for a value parameter's number, which it cannot know.</summary>
    private const string Elided = "…";

    /// <summary>
    /// `Person { … }`, or a variant by its path, as `ManyOption&lt;u8, Bool&gt;::Some { … }`, or `ManyOption::Some { … }`
    /// once <paramref name="inferred"/> gave its type arguments.
    /// </summary>
    public (CheckedRecord Built, CkType Type) Check(HirRecord literal, IReadOnlyList<CkType> inferred)
    {
        if (HirPathSegment.TypeIn(literal.Name) is { Arguments: not null } written)
        {
            var built = state.Program.Records.Find((RecordType)resolver.Resolve(written));
            Write(literal, built);
            return (built, built.Type);
        }

        if (Bare(literal) is not { } name)
        {
            return Variant(literal, Path(literal.Name, inferred));
        }

        var record = Record(literal.Name[^1]);
        if (record is RecordSymbol { Record.Head.Generics: not null })
        {
            var instance = Applied(name.Text);
            throw Refuse.At(state.Sink, literal.Name[^1].Span, name,
                $"nothing gives the type arguments of `{name.Text}` here, so `{name.Text} {{ … }}` has no type",
                $"Build it where a `{instance}` is expected, as in `let value: {instance} = {name.Text} {{ … }};`.", ErrorCodes.CannotInfer);
        }

        var declared = record is RecordSymbol ? state.Program.Records.Named(name.Text) ?? throw new ReportedRefusal()
            : throw Refuse.At(state.Sink, literal.Name[^1].Span, name, $"no record named `{name.Text}` is declared", "Declare it with `record`, or check the name.",
                ErrorCodes.UnknownType);
        return (declared, declared.Type);
    }

    /// <summary>
    /// The instance <paramref name="expected"/> of the generic record that <paramref name="literal"/> builds by its bare
    /// name, as `Pair { first: 1, second: true }` does where a `Pair&lt;Int, Bool&gt;` is expected, written into it; null
    /// when it builds no instance of it.
    /// </summary>
    public CheckedRecord? Instance(HirExpression literal, CkType expected)
    {
        if (literal is not HirRecord record)
        {
            return null;
        }

        if (HirPathSegment.TypeIn(record.Name) is not { Arguments: null } bare)
        {
            return null;
        }

        if (expected is not RecordType { Union: null, Arguments.Count: > 0 } instance)
        {
            return null;
        }

        if (Record(bare) is not RecordSymbol { Record: var declared } || declared.Name.Text != instance.Declared)
        {
            return null;
        }

        var built = state.Program.Records.Find(instance);
        Write(record, built);
        return built;
    }

    /// <summary>
    /// What <paramref name="name"/>, the bare name of a literal, names: a variant of an open data type that a record of
    /// that name is too, as the config's `OrderedMailbox`, names the record where it is built; null when no record
    /// takes the name.
    /// </summary>
    private static Symbol? Record(HirPathSegment name)
    {
        var symbol = Refuse.Resolved(name.Symbol.Value);
        if (symbol is OpenVariantSymbol open)
        {
            return open.Scoped;
        }

        return symbol;
    }

    /// <summary>
    /// `EndOfInput`, the bare name of a record of no field, which builds its one value: a value of no byte, which a
    /// union holds as its side's tag alone.
    /// </summary>
    public (CheckedRecord Built, CkType Type) Check(HirName name)
    {
        var declared = state.Program.Records.Named(name.Name.Text)
            ?? throw new InvalidOperationException($"compiler bug: `{name.Name.Text}` names a record of no field the program does not hold");
        Write(name, declared);
        return (declared, declared.Type);
    }

    /// <summary>`Color::Red`, a variant named by its path; a path read as a value names nothing else yet.</summary>
    public (CheckedRecord Built, CkType Type) Check(HirPath path) => Variant(path, Path(path.Segments, []));

    /// <summary>
    /// The path by which <paramref name="call"/> builds a variant, as `Option&lt;Int&gt;::Some(5)` or `Opt::Some(5)`
    /// through an alias does, or null.
    /// </summary>
    public static IReadOnlyList<HirPathSegment>? Builds(HirCall call) =>
        Owner(call) is [var owner, _] path && owner.Symbol.Value is DataSymbol or AliasSymbol ? path : null;

    /// <summary>
    /// The values that give the type arguments of a generic data type its path names without them, one per type
    /// parameter, each to be typed by itself: the argument of `Option::Some(9)`, or in
    /// `ManyOption::Some { a: x, b: y, c: 3 }` the field each type parameter types bare. Empty when the path writes
    /// its type arguments or names no generic data type. A type parameter no written field gives is refused.
    /// </summary>
    public IReadOnlyList<HirExpression> Inferring(HirExpression literal)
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
    public CheckedRecord? Variant(HirExpression literal, CheckedData data, CkType type)
    {
        if (Bare(literal) is not { } name || data.Variant(name.Text) is not { } variant)
        {
            return null;
        }

        if (((literal as HirCall)?.Callee ?? literal) is HirName { Symbol.Value: OpenVariantSymbol { Scoped: not null } } bound)
        {
            throw Refuse.At(state.Sink, bound,
                $"`{name.Text}` is both a variant of `{type}` and a name bound here",
                $"Name the variant by its path, as in `{Syntax.Path(data.Type.Source, name.Text)}`, or rename the binding.",
                ErrorCodes.AmbiguousName);
        }

        if (literal is HirCall { Callee: HirName callee })
        {
            state.Write(callee.Builds, variant);
        }

        return Variant(literal, (data, variant)).Built;
    }

    /// <summary>
    /// The lone name of what a bare name builds, `Red`, `Circle { r: 3 }` or `Some(5)`, or the type a path through a
    /// module names; null for any other path.
    /// </summary>
    private static Token? Bare(HirExpression literal)
    {
        if (literal is HirName name)
        {
            return name.Name;
        }

        if (literal is HirRecord record && HirPathSegment.TypeIn(record.Name) is { Arguments: null } bare)
        {
            return bare.Name;
        }

        if (literal is HirCall { Callee: HirName callee })
        {
            return callee.Name;
        }

        return null;
    }

    /// <summary>The path a variant literal or call names its variant by, or null for a bare name.</summary>
    private static IReadOnlyList<HirPathSegment>? Owner(HirExpression literal) =>
        literal is HirRecord { Name.Count: > 1 } record ? HirPathSegment.DataAndVariant(record.Name)
        : literal is HirCall { Callee: HirPath path } ? HirPathSegment.DataAndVariant(path.Segments) : null;

    /// <summary>
    /// Every field a literal writes, by name, with its value: a record literal's, or the field `value` that a call
    /// such as `Some(5)` fills with its one argument.
    /// </summary>
    private IReadOnlyList<(string Field, HirExpression Value)> Written(HirExpression literal) =>
        literal is HirCall call
            ? call.Arguments is [var only] ? [(RecordDeclarations.ValueField, only)] : throw ArgumentCount(call)
            : [.. ((HirRecord)literal).Fields.Select(init => (init.Name.Text, init.Value))];

    /// <summary>
    /// How the generic record or data type <paramref name="name"/> prints at its arguments in a help, as
    /// `Pair&lt;Int, Int&gt;`: `Int` for each type parameter, and `…` for each value parameter, named by its part.
    /// </summary>
    private string Applied(string name)
    {
        var parameters = state.Program.Records.Generic(name)!.Head.Generics!.Parameters;
        var arguments = new List<string>();
        foreach (var parameter in parameters)
        {
            if (parameter.Type is null)
            {
                arguments.Add(LanguageNames.Int);
                continue;
            }

            arguments.Add(Elided);
        }

        return DataType.Applied(name, parameters, arguments);
    }

    /// <summary>The generic data type the first name of a path names, as `Option`, or null.</summary>
    private static HirData? Generic(HirPathSegment owner) => owner.Symbol.Value is DataSymbol { Data: { Head.Generics: not null } data } ? data : null;

    private (CheckedRecord Built, CkType Type) Variant(HirExpression built, (CheckedData Data, CheckedRecord Variant) found)
    {
        Write(built, found.Variant);
        return (found.Variant, found.Data.Type);
    }

    /// <summary>Writes the variant <paramref name="built"/>, a bare name, a path, a record literal or a call, builds.</summary>
    private void Write(HirExpression built, CheckedRecord variant) => state.Write(((IHirBuilds)built).Builds, variant);

    /// <summary>
    /// The variant `Data::Variant` or `Data&lt;T&gt;::Variant` names, which the resolver settled. A generic data type
    /// named without type arguments takes them from <paramref name="inferred"/>, or is refused.
    /// </summary>
    private (CheckedData Data, CheckedRecord Variant) Path(IReadOnlyList<HirPathSegment> path, IReadOnlyList<CkType> inferred)
    {
        if (HirPathSegment.DataAndVariant(path) is not [var owner, { Arguments: null } member]
            || Refuse.Resolved(member.Symbol.Value) is not VariantSymbol named)
        {
            throw new ReportedRefusal();
        }

        var data = Instance(owner, member, inferred);
        var variant = data.Variant(named.Variant.Name.Text) ?? throw new ReportedRefusal();
        return (data, variant);
    }

    /// <summary>
    /// The data type the first name of a path names: a generic one named bare, as in `Option::Some(5)`, at the type
    /// arguments its value gave, else the type the name resolves to, at the arguments it writes, `Option&lt;Int&gt;`, or
    /// its alias gives, `Opt` of `type Opt = Option&lt;Int&gt;`.
    /// </summary>
    private CheckedData Instance(HirPathSegment owner, HirPathSegment member, IReadOnlyList<CkType> inferred)
    {
        if (owner.Arguments is null && Generic(owner) is { } generic)
        {
            return inferred.Count > 0 ? state.Program.Records.Find((DataType)resolver.Instance(generic, inferred)) : throw CannotInfer(owner, member);
        }

        return state.Program.Records.DataOf(resolver.Resolve(owner)) ?? throw Refuse.At(state.Sink, owner.Span,
            $"`{Spans.Text(owner.Span)}` is not a data type, so it has no variant `{member.Name.Text}`",
            "Only a data type has variants; reach one through its data type, as in `Option<Int>::None`.", ErrorCodes.NotData);
    }

    private ReportedRefusal CannotInfer(HirPathSegment owner, HirPathSegment member) =>
        Refuse.At(state.Sink, owner.Span,
            $"nothing gives the type arguments of `{owner.Name.Text}` here, so `{owner.Name.Text}::{member.Name.Text}` has no type",
            $"Write them, as in `{owner.Name.Text}<Int>::{member.Name.Text}`, or name the variant bare where its type is known, as in `let o: {owner.Name.Text}<Int> = {member.Name.Text};`.",
            ErrorCodes.CannotInfer);

    /// <summary>
    /// Every field <paramref name="literal"/> writes, each value with the type of its field of <paramref name="declared"/>,
    /// in the order written; a literal without braces writes none, and a value that gave a type argument is typed
    /// already. A field it does not declare the resolver refused, and a field left unwritten is refused at the end of
    /// the walk.
    /// </summary>
    public IEnumerable<(HirExpression Value, CkType Type)> Writes(HirExpression literal, CheckedRecord declared, CkType named)
    {
        var typed = Inferring(literal);
        return (literal is HirCall call ? Fills(call, declared, named) : Fields(literal, declared, named))
            .Where(write => !typed.Contains(write.Value));
    }

    /// <summary>The one value a call fills a variant written `Some&lt;T&gt;` with, its field `value`.</summary>
    private IEnumerable<(HirExpression Value, CkType Type)> Fills(HirCall call, CheckedRecord declared, CkType named)
    {
        VariantFields.RequireOneValue(declared, named, Spans.Written(call.Callee), state.Sink);
        if (call.Arguments.Count != 1)
        {
            throw ArgumentCount(call);
        }

        return [(call.Arguments[0], declared.Fields[0].Type)];
    }

    private ReportedRefusal ArgumentCount(HirCall call) =>
        Refuse.At(state.Sink, call, $"a variant written `<T>` holds one value, and this call passes {call.Arguments.Count}",
            $"Pass its one value, as in `{Spans.Text(call.Callee)}(5)`.", ErrorCodes.Arity);

    private IEnumerable<(HirExpression Value, CkType Type)> Fields(HirExpression literal, CheckedRecord declared, CkType named)
    {
        var written = new HashSet<string>(StringComparer.Ordinal);
        foreach (var init in (literal as HirRecord)?.Fields ?? [])
        {
            Refuse.Resolved(init.Symbol.Value);
            var field = VariantFields.Field(declared, named, init.Span, init.Name, written, state.Sink);
            yield return (init.Value, field.Type);
        }

        var missing = declared.Fields.FirstOrDefault(field => !written.Contains(field.Name));
        if (missing is not null)
        {
            throw Refuse.At(state.Sink, literal, $"this {VariantFields.Named(declared, named)} does not write its field `{missing.Name}`", "A record literal writes every field.", ErrorCodes.RecordFieldMissing);
        }
    }
}
