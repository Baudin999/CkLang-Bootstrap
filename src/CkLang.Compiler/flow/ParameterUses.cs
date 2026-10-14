using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Flow;

/// <summary>
/// How many times an expression reads <paramref name="parameter"/>, by the declaration each name refers to, and whether
/// a read may not run, or run many times: one in a branch of an `if`, in an arm of a `match` or in a comprehension's body. A branch that holds statements counts as such a read, since only
/// expressions are counted.
/// </summary>
public sealed class ParameterUses(HirValueParameter parameter, CheckedProgram program) : IHirExpressionVisitor<int>
{
    private int _branches;

    /// <summary>Whether a read lies in a branch, which runs only when its condition takes it.</summary>
    public bool InBranch { get; private set; }

    public int VisitName(HirName name)
    {
        if (Named.Of(name, program.Phase) is not ParameterSymbol { Parameter: var declared } || declared != parameter)
        {
            return 0;
        }

        InBranch |= _branches > 0;
        return 1;
    }

    public int VisitInteger(HirInteger literal) => 0;

    public int VisitString(HirString literal) => 0;

    public int VisitBool(HirBool literal) => 0;

    public int VisitList(HirList list) => list.Elements.Sum(element => element.Accept(this));

    public int VisitApply(HirApply application) => ExpectedLiterals.Operands(application).Sum(operand => operand.Accept(this));

    /// <summary>A test reads its subject, unless the subject is of a guarded type parameter, whose test each specialisation decides.</summary>
    public int VisitTypeTest(HirTypeTest test) =>
        TypeParameter.Testing(program.TypeOf(test.Subject)) is null ? test.Subject.Accept(this) : 0;

    public int VisitCoercion(HirCoercion coercion) => coercion.Value.Accept(this);

    public int VisitPath(HirPath path) => 0;

    /// <summary>
    /// A call reads the value of each of its callee's parameters, a receiver among them; one that builds a variant reads
    /// its arguments, and `xs.len()` reads xs.
    /// </summary>
    public int VisitCall(HirCall call) =>
        (program.Read(call.Builds) is not null ? call.Arguments
            : program.Read(call.Length) is { } measured ? [measured]
            : program.Arguments(call))
            .Sum(argument => argument.Accept(this));

    /// <summary>A lambda's body runs once per call to its parameter, none or many times, which counts as a read in a branch.</summary>
    public int VisitLambda(HirLambda lambda) => InBranches([lambda.Body]);

    /// <summary>An `if`, or a written operator's `if`, as `a &amp;&amp; b`, which reads its operands as the `if` it stands for does.</summary>
    public int VisitIf(HirIf conditional) => Reads(conditional);

    /// <summary>
    /// A match reads its subject once, and each arm in a branch. A known subject takes one arm, which always runs, and
    /// every other arm is dead.
    /// </summary>
    public int VisitMatch(HirMatch match) =>
        match.Subject.Accept(this) + (program.Picks(match, out var taken)
            ? Reads(taken!.Body)
            : InBranches(match.Arms.Select(arm => arm.Body)));

    public int VisitRecord(HirRecord record) => record.Fields.Sum(field => field.Value.Accept(this));

    public int VisitField(HirField field) => field.Target.Accept(this);

    public int VisitIndex(HirIndex index) => index.Target.Accept(this) + index.Index.Accept(this);

    /// <summary>
    /// A comprehension reads its iterable once, and its filter and body once per iteration, which counts as a read
    /// in a branch. A filter known false leaves a body that never runs.
    /// </summary>
    public int VisitCollect(HirCollect collect)
    {
        var loop = collect.Loop;
        var reads = ((HirOver)loop.Head).Iterable.Accept(this);
        _branches++;
        reads += loop.Body.Statements is [HirIfStatement { Ends: true } filter] ? Reads(filter.If) : Reads(loop.Body);
        _branches--;
        return reads;
    }

    /// <summary>
    /// The reads of <paramref name="choice"/>. A known condition takes one branch, which always runs, and the other
    /// branch is dead. A known number reads nothing; a decided `is` test reads its subject, as a known match does.
    /// </summary>
    private int Reads(HirIf choice)
    {
        if (program.Picks(choice, out var taken, out var decided))
        {
            return (decided?.Subject.Accept(this) ?? 0) + (taken is null ? 0 : Reads(taken));
        }

        return choice.Condition.Accept(this) + InBranches(choice.Otherwise is { } otherwise ? [choice.Then, otherwise] : [choice.Then]);
    }

    /// <summary>The reads of <paramref name="blocks"/>, each a branch, which may not run.</summary>
    private int InBranches(IEnumerable<HirBlock> blocks)
    {
        _branches++;
        var reads = blocks.Sum(Reads);
        _branches--;
        return reads;
    }

    /// <summary>The reads of a branch: its value, its tail or what a comprehension's body yields last.</summary>
    private int Reads(HirBlock block)
    {
        var (statements, value) = block.Statements is [.., HirYield yield] ? (block.Statements.Count - 1, yield.Value) : (block.Statements.Count, block.Tail);
        InBranch |= statements > 0;
        return value?.Accept(this) ?? 0;
    }
}
