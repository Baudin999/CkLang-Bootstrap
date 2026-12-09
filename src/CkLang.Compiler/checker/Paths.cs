using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Resolves a call's path: `Module::function` or `Game::Net::Socket::function` to the function the resolver settled its
/// last name to, and `Effect::operation` to the
/// function of the module that provides the effect, chosen at compile time. The resolver settled which module, effect,
/// function or operation each name refers to, and refused a path that names none.
/// </summary>
public sealed class Paths(Effects effects)
{
    public ResolvedCall Resolve(HirPath path, IReadOnlyList<HirExpression> arguments) => Resolve(path, arguments, instead: null);

    /// <summary>
    /// The call of <paramref name="path"/>, which names an operation of an effect, made as a call of the operation of
    /// that effect named <paramref name="operation"/> instead, which its provider answers: an awaited send is an `Ask`.
    /// </summary>
    public ResolvedCall Instead(HirPath path, IReadOnlyList<HirExpression> arguments, string operation) => Resolve(path, arguments, operation);

    private ResolvedCall Resolve(HirPath path, IReadOnlyList<HirExpression> arguments, string? instead)
    {
        if (path.Segments is not [_, .., var member])
        {
            throw new ReportedRefusal();
        }

        var settled = Refuse.Resolved(member.Symbol.Value);
        if (settled is FunctionSymbol function && instead is null)
        {
            return new ResolvedCall(function.Function, null, arguments, 0);
        }

        if (settled is not OperationSymbol operation)
        {
            throw new InvalidOperationException($"the path `{Spans.Text(path)}` settles to `{settled}`, which is no function and no operation");
        }

        var effect = operation.Effect.Name.Text;
        var provider = effects.Provider(effect, Spans.Written(path));
        var name = instead ?? member.Name.Text;
        var answer = effects.Functions(provider).FirstOrDefault(fn => fn.Name.Text == name) ?? throw new ReportedRefusal();
        return new ResolvedCall(answer, new Provided(effect, provider, effects.Mocked(provider, name)), arguments, 0);
    }
}
