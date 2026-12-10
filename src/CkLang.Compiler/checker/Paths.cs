using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Resolves a call's path: `Module::function` or `Game::Net::Socket::function` to the function the resolver settled its
/// last name to, and `Effect::operation` to the function of the module that provides the effect, chosen at compile
/// time. The stdlib is checked once for every project, before any config chose a provider, so its check resolves an
/// operation to the effect's declaration of it, and each program's build wires the provider its config chooses into the
/// call. The resolver settled which module, effect, function or operation each name refers to, and refused a path that
/// names none.
/// </summary>
public sealed class Paths
{
    /// <summary>The effects whose providers a project's config chose, or null in the stdlib's check, where none is chosen.</summary>
    private readonly Effects? _effects;

    private Paths(Effects? effects) => _effects = effects;

    /// <summary>The paths of a project's check, whose operations <paramref name="effects"/> resolve to their providers.</summary>
    public static Paths Chosen(Effects effects) => new(effects);

    /// <summary>The paths of the stdlib's check, whose operations each program's build wires to its provider.</summary>
    public static Paths Unchosen { get; } = new(null);

    public ResolvedCall Resolve(HirPath path, IReadOnlyList<HirExpression> arguments) => Resolve(path, arguments, instead: null);

    /// <summary>
    /// The call of <paramref name="path"/>, which names an operation of an effect, made as a call of the operation of
    /// that effect named <paramref name="operation"/> instead, which its provider answers: an awaited send is an `ask`.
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
        var name = instead ?? member.Name.Text;
        if (_effects is null)
        {
            var declared = operation.Effect.Operations.First(candidate => candidate.Name.Text == name);
            return new ResolvedCall(declared, null, arguments, 0) { Wired = effect };
        }

        var provider = _effects.Provider(effect, Spans.Written(path));
        var answer = _effects.Answer(provider, effect, name) ?? throw new ReportedRefusal();
        return new ResolvedCall(answer, new Provided(effect, provider, _effects.Mocked(provider, effect, name)), arguments, 0);
    }
}
