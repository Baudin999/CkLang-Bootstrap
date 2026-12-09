using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks each module constant once: at its own step, or earlier, the first time a size names it. A size in a type is
/// read while the program's types are declared, before the steps of the constants, so a constant a size names is
/// checked then, after the constants its type and its value read. Its value is the integer <see cref="KnownValues"/>
/// knows it holds, the one value a read of it has in an expression too, so layout computes from it as from a literal.
/// </summary>
public sealed class Constants(ConstantReads reads, ErrorSink sink)
{
    private const string SizeHelp = "A size names a constant of an integer type whose value is known when the program is built, as `cells` of `const cells: Int = 64;`.";

    /// <summary>
    /// Each constant whose check began: true once it held, and false until then, so a check that a refusal stopped,
    /// reported once already, stays false.
    /// </summary>
    private readonly Dictionary<HirConst, bool> _settled = new(ReferenceEqualityComparer.Instance);

    /// <summary>Each constant whose check runs now: a size that names one of them lies inside its own type.</summary>
    private readonly HashSet<HirConst> _checking = new(ReferenceEqualityComparer.Instance);

    /// <summary>What a check reads, given once the checker is made; null before.</summary>
    private Begun? _begun;

    /// <summary>
    /// The constants of a project's check, which read <paramref name="projectReads"/> and report into <paramref
    /// name="projectSink"/>, holding what this one, the stdlib's, settled: each stdlib constant is checked once.
    /// </summary>
    public Constants Extend(ConstantReads projectReads, ErrorSink projectSink)
    {
        if (_checking.Count > 0)
        {
            throw new InvalidOperationException("a project's check extends the stdlib's constants while one of them is checked");
        }

        var extended = new Constants(projectReads, projectSink);
        foreach (var (constant, held) in _settled)
        {
            extended._settled.Add(constant, held);
        }

        return extended;
    }

    /// <summary>
    /// Checks with <paramref name="checker"/> over <paramref name="program"/>, which are made with <paramref name="types"/>,
    /// the resolver that reads sizes here. The resolver is made first, so they are given here, before any step runs.
    /// </summary>
    public void Begin(TypeChecker checker, CheckedProgram program, TypeResolver types) => _begun = new(checker, program, types);

    /// <summary>Checks <paramref name="constant"/> unless it is settled, after each constant its type and its value read.</summary>
    public void Check(HirConst constant)
    {
        if (_settled.TryGetValue(constant, out var held))
        {
            if (!held)
            {
                throw new ReportedRefusal();
            }

            return;
        }

        var begun = Started(constant);
        _settled[constant] = false;
        _checking.Add(constant);
        try
        {
            reads.Require(constant, sink);
            foreach (var read in ConstantReads.Of(constant))
            {
                Check(read);
            }

            RequireMade(constant, begun.Types);
            begun.Checker.Const(constant);
        }
        finally
        {
            _checking.Remove(constant);
        }

        _settled[constant] = true;
    }

    /// <summary>
    /// Refuses <paramref name="constant"/> when its type names a record or a data type whose fields are being made now:
    /// a size of those fields reads the constant, so the constant reads itself.
    /// </summary>
    private void RequireMade(HirConst constant, TypeResolver types)
    {
        if (types.Making(constant.Type) is { } making)
        {
            throw Refuse.At(sink, constant.Type.Span,
                $"the constant `{constant.Name.Text}` reads itself, so it has no value: a size of `{making}` reads it, and its type names `{making}`",
                "Give the size a constant whose type does not depend on it.", ErrorCodes.ConstantCycle);
        }
    }

    /// <summary>
    /// The number <paramref name="constant"/> holds, which a size written as <paramref name="at"/> names: a constant of
    /// an integer type whose value is known when the program is built. A size inside the constant's own type, directly
    /// or through a record it holds, reads the constant itself.
    /// </summary>
    public Int128 Size(HirConst constant, HirSpan at)
    {
        if (_checking.Contains(constant))
        {
            throw Refuse.At(sink, at, $"the constant `{constant.Name.Text}` reads itself, so it has no value",
                "Give the size a constant whose type does not depend on it.", ErrorCodes.ConstantCycle);
        }

        Check(constant);
        var program = Started(constant).Program;
        var type = program.Read(constant.Stored);
        if (type is not IntegerType)
        {
            throw Refuse.At(sink, at, $"`{Spans.Text(at)}` names the constant `{constant.Name.Text}`, a `{type}`, and a size is an integer",
                SizeHelp, ErrorCodes.SizeNotConstant);
        }

        var value = constant.Value.Accept(program.Known);
        if (value is not { } number)
        {
            throw Refuse.At(sink, at, $"`{Spans.Text(at)}` names the constant `{constant.Name.Text}`, whose value is not known when the program is built",
                SizeHelp, ErrorCodes.SizeNotConstant);
        }

        return number;
    }

    /// <summary>What <see cref="Begin"/> gave, which every check of <paramref name="constant"/> reads.</summary>
    private Begun Started(HirConst constant) =>
        _begun ?? throw new InvalidOperationException($"compiler bug: the constant `{constant.Name.Text}` is checked before the checker is made");

    /// <summary>The checker, its program and the resolver it reads types with.</summary>
    private sealed record Begun(TypeChecker Checker, CheckedProgram Program, TypeResolver Types);
}
