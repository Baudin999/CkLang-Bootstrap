using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// The pass that resolves every name of one compile's HIR, the stdlib's units and the project's files alike, before
/// any type is known. It writes into each node that bears a name the <see cref="Symbol"/> it refers to: the declaring
/// node where the scope settles it, an open symbol where only types can, and a refusal where it names nothing or a
/// table holds it twice. It reports every refusal and goes on, and seals its slots when it ends, so the checker reads
/// them sealed.
/// </summary>
public static class NameResolver
{
    /// <summary>Resolves every name of <paramref name="program"/>, and answers its refusals in the order it met them.</summary>
    public static IReadOnlyList<Diagnostic> Resolve(HirProgram program)
    {
        var phase = program.Begin(HirPass.Resolve);
        var refusals = new Refusals();
        var declarations = Declarations.Of(program, refusals);
        var state = new ResolverState(phase, declarations, refusals);
        foreach (var file in program.Stdlib)
        {
            ItemNames.File(state, file, declarations.Stdlib);
        }

        foreach (var file in program.Files)
        {
            ItemNames.File(state, file, declarations.Project);
        }

        if (program.Config is { } config)
        {
            ItemNames.Config(state, config, declarations.Project);
        }

        program.Seal(phase);
        return refusals.All;
    }
}
