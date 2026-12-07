using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Resolves a call's path: `Module::function` to the function the resolver settled it to, and `Effect::operation` to the
/// function of the module that provides the effect, chosen at compile time. The resolver settled which module, effect,
/// function or operation each name refers to, and refused a path that names none.
/// </summary>
public sealed class Paths(Effects effects)
{
    public ResolvedCall Resolve(HirPath path, IReadOnlyList<HirExpression> arguments)
    {
        if (path.Segments is not [_, var member])
        {
            throw new ReportedRefusal();
        }

        var settled = Refuse.Resolved(member.Symbol.Value);
        if (settled is FunctionSymbol function)
        {
            return new ResolvedCall(function.Function, null, arguments, 0);
        }

        if (settled is not OperationSymbol operation)
        {
            throw new InvalidOperationException($"the path `{Spans.Text(path)}` settles to `{settled}`, which is no function and no operation");
        }

        var effect = operation.Effect.Name.Text;
        var provider = effects.Provider(effect, Spans.Written(path));
        var answer = effects.Functions(provider).FirstOrDefault(fn => fn.Name.Text == member.Name.Text) ?? throw new ReportedRefusal();
        return new ResolvedCall(answer, new Provided(effect, provider, effects.Mocked(effect, provider, member.Name.Text)), arguments, 0);
    }
}
