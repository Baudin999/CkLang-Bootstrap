using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Which function calls which, as the checker reads the calls. A function has one static region, so a call cycle would
/// overwrite the region of a call still running: every cycle, direct or mutual, is refused, at the call that closes it.
/// </summary>
public sealed class CallGraph
{
    private const string Arrow = " -> ";

    private readonly Dictionary<FnDecl, List<(CallExpression Call, FnDecl Callee)>> _calls = new(ReferenceEqualityComparer.Instance);
    private FnDecl? _caller;

    /// <summary>The function whose body the checker reads from here on.</summary>
    public void Enter(FnDecl caller)
    {
        _caller = caller;
        _calls[caller] = [];
    }

    public void Add(CallExpression call, FnDecl callee) =>
        _calls[_caller ?? throw new InvalidOperationException("a call was read outside a function")].Add((call, callee));

    /// <summary>Walks the calls from every function in source order and refuses the first cycle it meets.</summary>
    public void RequireAcyclic()
    {
        var done = new HashSet<FnDecl>(ReferenceEqualityComparer.Instance);
        foreach (var function in _calls.Keys)
        {
            Walk(function, [], done);
        }
    }

    private void Walk(FnDecl function, List<FnDecl> path, HashSet<FnDecl> done)
    {
        if (done.Contains(function))
        {
            return;
        }

        path.Add(function);
        foreach (var (call, callee) in _calls.GetValueOrDefault(function) ?? [])
        {
            if (path.Contains(callee))
            {
                throw Cycle(call, [.. path.SkipWhile(member => member != callee), callee]);
            }

            Walk(callee, path, done);
        }

        path.RemoveAt(path.Count - 1);
        done.Add(function);
    }

    private static DiagnosticException Cycle(CallExpression call, IEnumerable<FnDecl> cycle) =>
        new DiagnosticException(call.File, call.Span,
            $"this call closes the cycle `{string.Join(Arrow, cycle.Select(member => member.Name.Text))}`; recursion is not delivered yet",
            "Every function has one static region, which a call back into it would overwrite. Write the loop with `while<N>`.",
            code: ErrorCodes.Recursion);
}
