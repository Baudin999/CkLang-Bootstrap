using System.Globalization;
using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Flow;

/// <summary>
/// Decides, over the whole static call graph and before any layout, how every call lowers. The rules, in order: a
/// call to a leaf, a body of one expression and no statement, substitutes, and folds to its constant when every value
/// it reads is known; a callee with one call site in the program inlines; anything else wraps, into a specialization
/// named after its callee, which every call site with the same binding shares. Bounded recursion is the seam for a
/// fourth rule. A lambda passed to a parameter of type `Fn` binds like a record: by the place it was written, so a
/// wrapped callee takes one specialization per lambda. A function passed by its name binds by the function, and each
/// call to the parameter is a site of that function, decided by the same rules.
/// </summary>
public static class CallFlow
{
    private const string LeafReason = "leaf";
    private const string SingleSiteReason = "single call site";
    private static readonly IReadOnlySet<HirValueParameter> NoSlots = new HashSet<HirValueParameter>();

    public static IReadOnlyDictionary<CallSite, CallDecision> Plan(CheckedProgram program) =>
        program.Calls.Sites.ToDictionary<CallSite, CallSite, CallDecision>(site => site, site => Decide(site, program), ReferenceEqualityComparer.Instance);

    /// <summary>The expression of a function whose body is that one expression and no statement; else null.</summary>
    public static HirExpression? Leaf(HirFn function) =>
        function.Body is { Statements.Count: 0, Tail: { } value } ? value : null;

    /// <summary>How <paramref name="site"/> lowers, and what each of its callee's parameters of type `Fn` takes.</summary>
    private static CallDecision Decide(CallSite site, CheckedProgram program)
    {
        var decision = Kind(site, program);
        return decision with { Reason = decision.Reason + Lambdas(site, program) };
    }

    /// <summary>
    /// What each parameter of type `Fn` takes at <paramref name="site"/>, as `, keep takes the lambda at 5:20`,
    /// `, keep takes fn isEven` or `, keep takes k`: wherever the callee calls it, the lambda's body lowers, or the
    /// function is called.
    /// </summary>
    private static string Lambdas(CallSite site, CheckedProgram program) =>
        string.Concat(site.Callee.Signature.Parameters.Parameters.Zip(site.Arguments)
            .Where(pair => program.StoredOf(pair.First) is FnType)
            .Select(pair => $", {pair.First.Name.Text} takes {Taken(pair.Second, program)}"));

    private static string Taken(HirExpression argument, CheckedProgram program)
    {
        if (Named.Function(Named.Of(argument, program.Phase)) is { } function)
        {
            return $"{Syntax.Fn} {function.Name.Text}";
        }

        if (argument is not HirLambda lambda)
        {
            return Refuse.Text(argument);
        }

        var (line, column) = lambda.Span.File.Position(lambda.Span.Span.Start);
        return $"the lambda at {line}:{column}";
    }

    private static CallDecision Kind(CallSite site, CheckedProgram program)
    {
        if (Leaf(site.Callee) is { } leaf)
        {
            return Substitute(site, leaf, program);
        }

        var sites = program.Calls.To(site.Callee).Count;
        return sites == 1
            ? new CallDecision(site, SingleSiteReason, CallKind.Inline, null, NoSlots)
            : new CallDecision(site, $"called from {sites} sites", CallKind.Wrap, null, NoSlots);
    }

    /// <summary>
    /// A known call folds. Otherwise each argument takes its parameter's place in the leaf's expression, except a
    /// costly argument its parameter reads more than once, any argument but a literal its parameter never reads, and
    /// any argument but a literal or a name its parameter reads in a branch of an `if`, which lowers once into a slot:
    /// it still runs, and may still raise, whichever branch the condition takes. A name counts as a name only when it
    /// holds a value: a parameter of a caller that is itself a leaf may stand for its own argument expression.
    /// </summary>
    private static CallDecision Substitute(CallSite site, HirExpression leaf, CheckedProgram program)
    {
        if (new CallFold(program, site.Call).Value is { } value)
        {
            return new CallDecision(site, $"{LeafReason}, folds to {value.ToString(CultureInfo.InvariantCulture)}", CallKind.Substitute,
                value, NoSlots);
        }

        var held = Held(site.Caller, program);
        var slots = site.Callee.Signature.Parameters.Parameters
            .Zip(site.Arguments, (parameter, argument) => (parameter, Value: argument))
            .Where(pair => program.StoredOf(pair.parameter) is not FnType
                && TakesSlot(new ParameterUses(pair.parameter, program), leaf, pair.Value, held))
            .Select(pair => pair.parameter)
            .ToHashSet();
        var reason = string.Concat(slots.Select(parameter => $", {parameter.Name.Text} in a slot"));
        return new CallDecision(site, $"{LeafReason}{reason}", CallKind.Substitute, null, slots);
    }

    private static bool TakesSlot(ParameterUses uses, HirExpression leaf, HirExpression argument, Func<HirExpression, bool> held)
    {
        var reads = leaf.Accept(uses);
        return uses.InBranch ? !held(argument)
            : reads == 0 ? argument is not HirInteger
            : reads > 1 && !Cheap(argument, held);
    }

    /// <summary>A literal, a name, or a field or element read of cheap parts: read again at each use, it costs nothing.</summary>
    private static bool Cheap(HirExpression argument, Func<HirExpression, bool> held) => held(argument) || CheapRead(argument, held);

    private static bool CheapRead(HirExpression read, Func<HirExpression, bool> held) =>
        read is HirField field ? Cheap(field.Target, held)
            : read is HirIndex index && Cheap(index.Target, held) && Cheap(index.Index, held);

    /// <summary>
    /// Whether a bare argument in <paramref name="caller"/> holds its value: a literal, or a name that holds its value.
    /// A parameter of a leaf caller may be substituted, and then each read of it lowers its argument again.
    /// </summary>
    private static Func<HirExpression, bool> Held(HirFn caller, CheckedProgram program) => bare =>
        bare is HirInteger
        || bare is HirName name
            && !(Leaf(caller) is not null && Named.Of(name, program.Phase) is ParameterSymbol { Parameter: HirValueParameter parameter }
                && caller.Signature.Parameters.Parameters.Contains(parameter));
}
