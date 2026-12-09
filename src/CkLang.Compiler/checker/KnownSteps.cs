using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The statements of a body that a <see cref="KnownRun"/> runs, each in turn, with <see cref="KnownValues"/> of the run:
/// a `let` holds its value, `mut name with value` writes a `let mut`, an `if` runs the branch its known condition takes,
/// and a `while` runs its body while its known condition holds, at most its bound. Each answers whether it ran: one
/// that reads a value the run does not know, or that it cannot run yet, a call's effect, a write of a field or a slot,
/// a `for`, a `match` or a region, leaves the run to the running program, and so does a `while` past its bound, which
/// raises when it runs.
/// </summary>
public sealed class KnownSteps(KnownValues values, KnownRun run, HirPhase phase) : IHirStatementVisitor<bool>
{
    /// <summary>Whether every one of <paramref name="statements"/> ran, in order.</summary>
    public bool Ran(IEnumerable<HirStatement> statements)
    {
        foreach (var statement in statements)
        {
            if (!run.Step())
            {
                return false;
            }

            if (!statement.Accept(this))
            {
                return false;
            }
        }

        return true;
    }

    public bool VisitLet(HirLet let)
    {
        run.Write(let, let.Binding.Value.Accept(values));
        return true;
    }

    public bool VisitWrite(HirWrite write)
    {
        if (write.Target is not HirName name || Named.Let(name.Symbol.Value) is not { Mut: not null } let)
        {
            return false;
        }

        run.Write(let, write.Value.Accept(values));
        return true;
    }

    public bool VisitCallStatement(HirCallStatement statement) => false;

    public bool VisitUpdate(HirUpdate update) => false;

    public bool VisitRegion(HirRegion region) => false;

    public bool VisitYield(HirYield yield) => false;

    public bool VisitMatchStatement(HirMatchStatement statement) => false;

    public bool VisitIfStatement(HirIfStatement statement)
    {
        if (values.Choose(statement.If) is not { Work: null } choice)
        {
            return false;
        }

        if (choice.Code is not { } code)
        {
            return true;
        }

        return Ran(code.Statements);
    }

    public bool VisitLoop(HirLoop loop)
    {
        if (loop.Head is not HirWhile head || head.Most.Read(phase) is not { } most)
        {
            return false;
        }

        for (var round = 0; round <= most; round++)
        {
            if (head.Condition.Accept(values) is not { } holds)
            {
                return false;
            }

            if (holds == 0)
            {
                return true;
            }

            if (round == most || !run.Step())
            {
                return false;
            }

            if (!Ran(loop.Body.Statements))
            {
                return false;
            }
        }

        return false;
    }
}
