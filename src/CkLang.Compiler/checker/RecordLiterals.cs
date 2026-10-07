using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks what builds a record: a record literal names a declared record and writes every field exactly once with a
/// value of its type. A variant of a data type is built the same way. It is named
/// by its path, `Shape::Circle { r: 3 }` or `Color::Red`, or by its bare name, `Circle { r: 3 }` or `Red`, where its
/// data type is expected; without braces it writes no field. A variant takes the type of its data type, and the checker
/// notes which variant it builds.
/// </summary>
public sealed class RecordLiterals(CheckedProgram program, TypeResolver resolver, Scopes scopes, ExpectedTypes expected)
{
    private const string UndeliveredHelp = "This compiler checks a path in a stdlib unit's operator and impl bodies alone so far.";

    public CkType Check(RecordExpression literal)
    {
        if (Bare(literal) is not var (name, fields))
        {
            return Variant(literal, literal.Fields, Path(literal.Name, literal, owner => new DiagnosticException(literal.File,
                owner.Span, $"no data type named `{owner.Text}` is declared", "Declare it with `data`, or check the name.",
                code: ErrorCodes.UnknownType)));
        }

        var declared = program.Records.Named(name.Text)
            ?? throw new DiagnosticException(literal.File, name.Span,
                $"no record named `{name.Text}` is declared", "Declare it with `record`, or check the name.",
                code: ErrorCodes.UnknownType);
        Fields(literal, fields, declared);
        return declared.Type;
    }

    /// <summary>`Color::Red`, a variant named by its path; a path read as a value names nothing else yet.</summary>
    public CkType Check(PathExpression path) => Variant(path, [], Path(path.Segments, path, _ => new DiagnosticException(
        path.File, path.Span, $"`{path.File.Slice(path.Span)}` is a path, which is not delivered in programs yet", UndeliveredHelp)));

    /// <summary>
    /// Whether <paramref name="literal"/> names a variant of <paramref name="expected"/> by its bare name, as `Red` or
    /// `Circle { r: 3 }` do where a value of their data type is expected; then it builds that variant. A bare name
    /// that is also bound here is refused, since nothing in CkLang shadows; the variant's path names it alone.
    /// </summary>
    public bool Fits(Expression literal, DataType expected)
    {
        var data = program.Records.Find(expected);
        if (Bare(literal) is not var (name, fields) || data.Variant(name.Text) is not { } variant)
        {
            return false;
        }

        if (literal is NameExpression named)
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

        Variant(literal, fields, (data, variant));
        return true;
    }

    /// <summary>The lone name and the fields of what a bare name builds, `Red` or `Circle { r: 3 }`; null for a path.</summary>
    private static (Token Name, IReadOnlyList<FieldInit> Fields)? Bare(Expression literal) =>
        literal is NameExpression name ? (name.Name, Array.Empty<FieldInit>())
        : literal is RecordExpression record && PathSegment.Bare(record.Name) is { } bare ? (bare, record.Fields) : null;

    private DataType Variant(Expression built, IReadOnlyList<FieldInit> fields, (CheckedData Data, CheckedRecord Variant) found)
    {
        Fields(built, fields, found.Variant);
        program.Variants.Note(built, found.Variant);
        return found.Data.Type;
    }

    /// <summary>
    /// The variant `Data::Variant` names. A path through a type that is not a data type, or to a variant its data type
    /// does not declare, is refused; one through no type at all by <paramref name="undeclared"/>, handed the first name.
    /// </summary>
    private (CheckedData Data, CheckedRecord Variant) Path(IReadOnlyList<PathSegment> path, Node at,
        Func<Token, DiagnosticException> undeclared)
    {
        if (path is not [{ Arguments: null } owner, { Arguments: null } member])
        {
            throw new DiagnosticException(at.File, at.Span,
                $"`{at.File.Slice(TextSpan.Cover(path[0].Span, path[^1].Span))}` names no variant",
                "A variant is named by its data type and its own name, as in `Color::Red`.", code: ErrorCodes.UnknownType);
        }

        var data = program.Records.NamedData(owner.Name.Text) ?? throw (resolver.Declares(owner.Name.Text)
            ? new DiagnosticException(at.File, owner.Name.Span,
                $"`{owner.Name.Text}` is not a data type, so it has no variant `{member.Name.Text}`",
                "Only a data type has variants; reach one through its data type, as in `Color::Red`.", code: ErrorCodes.NotData)
            : undeclared(owner.Name));
        var variant = data.Variant(member.Name.Text) ?? throw new DiagnosticException(at.File, member.Name.Span,
            $"the data type `{data.Type}` has no variant `{member.Name.Text}`", "Name a variant the data type declares.",
            code: ErrorCodes.UnknownType);
        return (data, variant);
    }

    /// <summary>Every field of <paramref name="declared"/> written exactly once, each with a value of its type.</summary>
    private void Fields(Expression literal, IReadOnlyList<FieldInit> inits, CheckedRecord declared)
    {
        var written = new HashSet<string>(StringComparer.Ordinal);
        foreach (var init in inits)
        {
            var field = declared.Field(init.Name.Text)
                ?? throw new DiagnosticException(init.File, init.Name.Span,
                    $"{declared.Type} has no field `{init.Name.Text}`", "Write only the fields the record declares.");
            if (!written.Add(field.Name))
            {
                throw new DiagnosticException(init.File, init.Name.Span, $"the field `{field.Name}` is written twice",
                    "Write each field once.");
            }

            expected.Expect(init.Value, field.Type);
        }

        var missing = declared.Fields.FirstOrDefault(field => !written.Contains(field.Name));
        if (missing is not null)
        {
            throw new DiagnosticException(literal.File, literal.Span,
                $"this {declared.Type} does not write its field `{missing.Name}`", "A record literal writes every field.");
        }
    }
}
