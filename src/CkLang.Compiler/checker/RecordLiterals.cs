using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks what builds a record: a record literal names a declared record and writes every field exactly once with a
/// value of its type. A variant of a data type is built the same way. It is named
/// by its path, `Shape::Circle { r: 3 }` or `Color::Red`, or by its bare name, `Circle { r: 3 }` or `Red`, where its
/// data type is expected; without braces it writes no field. A variant of a generic data type is reached through an
/// instantiation, `Option&lt;Int&gt;::None`, and one written `Some&lt;T&gt;` is also built by a call that fills its one field,
/// `Option&lt;Int&gt;::Some(5)`, or `Some(5)` where its data type is expected. `Option::Some(5)` takes T from the type
/// of its argument, typed by itself. A variant takes the type of its data type, and the checker notes which variant it
/// builds. Each answers the record or variant built, whose fields <see cref="Writes"/> lists for the checker to fit.
/// </summary>
public sealed class RecordLiterals(CheckedProgram program, TypeResolver resolver, Scopes scopes)
{
    private const string UndeliveredHelp = "This compiler checks a path in a stdlib unit's operator and impl bodies alone so far.";

    public (CheckedRecord Built, CkType Type) Check(RecordExpression literal)
    {
        if (Bare(literal) is not { } name)
        {
            return Variant(literal, Path(literal.Name, literal, owner => new DiagnosticException(literal.File,
                owner.Span, $"no data type named `{owner.Text}` is declared", "Declare it with `data`, or check the name.",
                code: ErrorCodes.UnknownType)));
        }

        var declared = program.Records.Named(name.Text)
            ?? throw new DiagnosticException(literal.File, name.Span,
                $"no record named `{name.Text}` is declared", "Declare it with `record`, or check the name.",
                code: ErrorCodes.UnknownType);
        return (declared, declared.Type);
    }

    /// <summary>`Color::Red`, a variant named by its path; a path read as a value names nothing else yet.</summary>
    public (CheckedRecord Built, CkType Type) Check(PathExpression path) => Variant(path, Path(path.Segments, path, _ => new DiagnosticException(
        path.File, path.Span, $"`{path.File.Slice(path.Span)}` is a path, which is not delivered in programs yet", UndeliveredHelp)));

    /// <summary>Whether <paramref name="call"/> builds a variant by its path, as `Option&lt;Int&gt;::Some(5)` does.</summary>
    public bool Builds(CallExpression call) =>
        call.Callee is PathExpression { Segments: [var owner, _] }
        && (program.Records.NamedData(owner.Name.Text) is not null || Generic(owner) is not null);

    /// <summary>
    /// The one argument whose type, typed by itself, gives the type argument of `Option::Some(5)`, or null when the
    /// call writes its type arguments.
    /// </summary>
    public Expression? Inferring(CallExpression call)
    {
        if (!Infers(call))
        {
            return null;
        }

        return call.Arguments is [var only] ? only.Value : throw ArgumentCount(call);
    }

    /// <summary>`Option&lt;Int&gt;::Some(5)`, or `Option::Some(5)` once <paramref name="inferred"/> gave its type argument.</summary>
    public (CheckedRecord Built, CkType Type) Check(CallExpression call, CkType? inferred) =>
        Variant(call, Path(((PathExpression)call.Callee).Segments, call, owner => new DiagnosticException(call.File,
            owner.Span, $"no data type named `{owner.Text}` is declared", "Declare it with `data`, or check the name.",
            code: ErrorCodes.UnknownType), inferred));

    /// <summary>
    /// The variant of <paramref name="expected"/> that <paramref name="literal"/> builds by its bare name, as `Red` or
    /// `Circle { r: 3 }` do where a value of their data type is expected, or null when it names none. A bare name
    /// that is also bound here is refused, since nothing in CkLang shadows; the variant's path names it alone.
    /// </summary>
    public CheckedRecord? Variant(Expression literal, DataType expected)
    {
        var data = program.Records.Find(expected);
        if (Bare(literal) is not { } name || data.Variant(name.Text) is not { } variant)
        {
            return null;
        }

        if (((literal as CallExpression)?.Callee ?? literal) is NameExpression named)
        {
            if (scopes.Bound(named) is not null)
            {
                throw new DiagnosticException(named.File, named.Span,
                    $"`{name.Text}` is both a variant of `{data.Type}` and a name bound here",
                    $"Name the variant by its path, as in `{Syntax.Path(data.Type.Name, name.Text)}`, or rename the binding.",
                    code: ErrorCodes.AmbiguousName);
            }

            program.Names.Note(named, variant.Declaration);
        }

        return Variant(literal, (data, variant)).Built;
    }

    /// <summary>The lone name of what a bare name builds, `Red`, `Circle { r: 3 }` or `Some(5)`; null for a path.</summary>
    private static Token? Bare(Expression literal) =>
        literal is NameExpression name ? name.Name
        : literal is RecordExpression record ? PathSegment.Bare(record.Name)
        : literal is CallExpression { Callee: NameExpression callee } ? callee.Name : null;

    /// <summary>Whether <paramref name="call"/> names a generic data type without its type arguments.</summary>
    private bool Infers(CallExpression call) =>
        call.Callee is PathExpression { Segments: [{ Arguments: null } owner, _] } && Generic(owner) is not null;

    /// <summary>The generic data type the first name of a path names, as `Option`, or null.</summary>
    private DataDecl? Generic(PathSegment owner) => resolver.Generic(owner.Name.Text);

    private (CheckedRecord Built, CkType Type) Variant(Expression built, (CheckedData Data, CheckedRecord Variant) found) =>
        (program.Variants.Note(built, found.Variant), found.Data.Type);

    /// <summary>
    /// The variant `Data::Variant` or `Data&lt;T&gt;::Variant` names. A path through a type that is not a data type, or to
    /// a variant its data type does not declare, is refused; one through no type at all by <paramref name="undeclared"/>,
    /// handed the first name. A generic data type named without type arguments takes them from
    /// <paramref name="inferred"/>, or is refused.
    /// </summary>
    private (CheckedData Data, CheckedRecord Variant) Path(IReadOnlyList<PathSegment> path, Node at,
        Func<Token, DiagnosticException> undeclared, CkType? inferred = null)
    {
        if (path is not [var owner, { Arguments: null } member])
        {
            throw new DiagnosticException(at.File, at.Span,
                $"`{at.File.Slice(TextSpan.Cover(path[0].Span, path[^1].Span))}` names no variant",
                "A variant is named by its data type and its own name, as in `Color::Red`.", code: ErrorCodes.UnknownType);
        }

        var data = Instance(owner, member, inferred) ?? program.Records.NamedData(owner.Name.Text) ?? throw (resolver.Declares(owner.Name.Text)
            ? new DiagnosticException(at.File, owner.Name.Span,
                $"`{owner.Name.Text}` is not a data type, so it has no variant `{member.Name.Text}`",
                "Only a data type has variants; reach one through its data type, as in `Color::Red`.", code: ErrorCodes.NotData)
            : undeclared(owner.Name));
        var variant = data.Variant(member.Name.Text) ?? throw new DiagnosticException(at.File, member.Name.Span,
            $"the data type `{data.Type}` has no variant `{member.Name.Text}`", "Name a variant the data type declares.",
            code: ErrorCodes.UnknownType);
        return (data, variant);
    }

    /// <summary>
    /// The instantiation the first name of a path writes, `Option&lt;Int&gt;`, or the one a generic data type takes from
    /// the type its argument gave, as in `Option::Some(5)`; null for a name with neither, which names a data type alone.
    /// </summary>
    private CheckedData? Instance(PathSegment owner, PathSegment member, CkType? inferred)
    {
        if (owner.Arguments is not null)
        {
            var written = new TypeRef(owner.File, owner.Name, owner.Arguments);
            return resolver.Resolve(written) is DataType type ? program.Records.Find(type) : throw new DiagnosticException(owner.File,
                owner.Span, $"`{owner.File.Slice(owner.Span)}` is not a data type, so it has no variant `{member.Name.Text}`",
                "Only a data type has variants; reach one through its data type, as in `Option<Int>::None`.", code: ErrorCodes.NotData);
        }

        if (Generic(owner) is not { } generic)
        {
            return null;
        }

        var variant = generic.Variants.FirstOrDefault(variant => variant.Name.Text == member.Name.Text)
            ?? throw new DiagnosticException(member.File, member.Name.Span,
                $"the data type `{owner.Name.Text}` has no variant `{member.Name.Text}`", "Name a variant the data type declares.",
                code: ErrorCodes.UnknownType);
        return inferred is not null && generic.Generics!.Parameters.Count == 1 && variant is { FieldList: null, Generics.Parameters: [_] }
            ? program.Records.Find(resolver.Instance(generic, [inferred]))
            : throw new DiagnosticException(owner.File, owner.Span,
                $"nothing gives the type arguments of `{owner.Name.Text}` here, so `{owner.Name.Text}::{member.Name.Text}` has no type",
                $"Write them, as in `{owner.Name.Text}<Int>::{member.Name.Text}`, or name the variant bare where its type is known, as in `let o: {owner.Name.Text}<Int> = {member.Name.Text};`.",
                code: ErrorCodes.CannotInfer);
    }

    /// <summary>
    /// Every field <paramref name="literal"/> writes, each value with the type of its field of <paramref name="declared"/>,
    /// in the order written; a literal without braces writes none. A field it does not declare or writes twice is
    /// refused when the walk reaches it, and a field left unwritten at the end of the walk.
    /// </summary>
    public IEnumerable<(Expression Value, CkType Type)> Writes(Expression literal, CheckedRecord declared) =>
        literal is CallExpression call ? Fills(call, declared) : Fields(literal, declared);

    /// <summary>
    /// The one value a call fills a variant written `Some&lt;T&gt;` with, its field `value`; none when that value gave
    /// the variant its type argument, since it is typed already.
    /// </summary>
    private IEnumerable<(Expression Value, CkType Type)> Fills(CallExpression call, CheckedRecord declared)
    {
        if (declared.Declaration is not { FieldList: null, Generics.Parameters: [_] })
        {
            throw new DiagnosticException(call.File, call.Callee.Span,
                $"`{declared.Type}` is not written `{declared.Declaration.Name.Text}<T>`, so no call builds it",
                $"Build it with its fields in braces, or by its name alone when it has none, as in `{declared.Type}`.");
        }

        if (call.Arguments.Count != 1)
        {
            throw ArgumentCount(call);
        }

        return Infers(call) ? [] : [(call.Arguments[0].Value, declared.Fields[0].Type)];
    }

    private static DiagnosticException ArgumentCount(CallExpression call) =>
        new(call.File, call.Span, $"a variant written `<T>` holds one value, and this call passes {call.Arguments.Count}",
            $"Pass its one value, as in `{call.File.Slice(call.Callee.Span)}(5)`.", code: ErrorCodes.Arity);

    private static IEnumerable<(Expression Value, CkType Type)> Fields(Expression literal, CheckedRecord declared)
    {
        var written = new HashSet<string>(StringComparer.Ordinal);
        foreach (var init in (literal as RecordExpression)?.Fields ?? [])
        {
            var field = declared.Field(init.Name.Text)
                ?? throw new DiagnosticException(init.File, init.Name.Span,
                    $"{declared.Type} has no field `{init.Name.Text}`", "Write only the fields the record declares.");
            if (!written.Add(field.Name))
            {
                throw new DiagnosticException(init.File, init.Name.Span, $"the field `{field.Name}` is written twice",
                    "Write each field once.");
            }

            yield return (init.Value, field.Type);
        }

        var missing = declared.Fields.FirstOrDefault(field => !written.Contains(field.Name));
        if (missing is not null)
        {
            throw new DiagnosticException(literal.File, literal.Span,
                $"this {declared.Type} does not write its field `{missing.Name}`", "A record literal writes every field.");
        }
    }
}
