using System.Globalization;
using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>
/// Decides, over the whole static call graph and before any layout, how every call lowers. The rules, in order: a
/// call to a leaf, a body of one expression and no statement, substitutes, and folds to its constant when every value
/// it reads is known; a callee with one call site in the program inlines; anything else wraps, into a specialization
/// named after its callee, which every call site with the same binding shares. Bounded recursion is the seam for a
/// fourth rule.
/// </summary>
public static class CallFlow
{
    private const string LeafReason = "leaf";
    private const string SingleSiteReason = "single call site";

    /// <summary>Every call's decision, found by its call.</summary>
    public static NodeTable<CallExpression, CallDecision> Plan(CheckedProgram program)
    {
        var plan = new NodeTable<CallExpression, CallDecision>();
        var fold = new CallFold(program);
        foreach (var site in program.Calls.Sites)
        {
            plan.Note(site.Call, Decide(site, program, fold));
        }

        return plan;
    }

    /// <summary>The expression of a function whose body is that one expression and no statement; else null.</summary>
    public static Expression? Leaf(FnDecl function) =>
        function.Body is { Statements.Count: 0, Tail: { } value } ? value : null;

    private static CallDecision Decide(CallSite site, CheckedProgram program, CallFold fold)
    {
        if (Leaf(site.Callee) is { } leaf)
        {
            return Substitute(site, leaf, program.Names, fold);
        }

        var sites = program.Calls.To(site.Callee).Count;
        return sites == 1
            ? new CallDecision(site, SingleSiteReason, null, null)
            : new CallDecision(site, $"called from {sites} sites", site.Callee.Name.Text, null);
    }

    /// <summary>
    /// A known call folds. Otherwise each argument takes its parameter's place in the leaf's expression, except a
    /// costly argument its parameter reads more than once, and any argument but a literal its parameter never reads,
    /// which lowers once into a slot: it still runs, and may still raise.
    /// </summary>
    private static CallDecision Substitute(CallSite site, Expression leaf, NodeTable<NameExpression, Node> names, CallFold fold)
    {
        if (fold.Of(site.Call) is { } value)
        {
            return new CallDecision(site, $"{LeafReason}, folds to {value.ToString(CultureInfo.InvariantCulture)}", null,
                new Substituted(value, new HashSet<Parameter>()));
        }

        var slots = site.Callee.Signature.Parameters.Parameters
            .Zip(site.Call.Arguments, (parameter, argument) => (parameter, argument.Value))
            .Where(pair => TakesSlot(leaf.Accept(new ParameterUses(pair.parameter, names)), pair.Value))
            .Select(pair => pair.parameter)
            .ToHashSet();
        var reason = string.Concat(slots.Select(parameter => $", {parameter.Name.Text} in a slot"));
        return new CallDecision(site, $"{LeafReason}{reason}", null, new Substituted(null, slots));
    }

    private static bool TakesSlot(int uses, Expression argument) =>
        uses == 0 ? ExpectedLiterals.Unwrap(argument) is not IntegerExpression : uses > 1 && !Cheap(argument);

    /// <summary>A literal, a name, or a field or element read of cheap parts: read again at each use, it costs nothing.</summary>
    private static bool Cheap(Expression argument)
    {
        var bare = ExpectedLiterals.Unwrap(argument);
        return bare is IntegerExpression or NameExpression || CheapRead(bare);
    }

    private static bool CheapRead(Expression read) =>
        read is FieldExpression field ? Cheap(field.Target) : read is IndexExpression index && Cheap(index.Target) && Cheap(index.Index);
}
