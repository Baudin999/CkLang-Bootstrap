using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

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
    /// <summary>The types the stdlib declares for every program: `Int`, the type an integer literal takes, `Bool` and `Char`.</summary>
    private static readonly string[] Needed = [IntegerType.IntName, BoolType.BoolName, CharType.CharName];

    /// <summary>
    /// Resolves every name of <paramref name="program"/>, and reports each refusal into <paramref name="sink"/> as it
    /// meets it. The stdlib's units come first, and a program is read only over a stdlib that holds: when a unit is
    /// refused, or the stdlib declares no type of <see cref="Needed"/>, refused at <paramref name="types"/>, the unit
    /// that declares them, no file of the program is resolved, and this answers false. The phase is not sealed then:
    /// nothing reads a program over a refused stdlib.
    /// </summary>
    public static bool Resolve(HirProgram program, HirFile types, ErrorSink sink)
    {
        var phase = program.Begin(HirPass.Resolve);
        var refusals = new Refusals(sink);
        var declarations = Declarations.Of(program, phase, refusals);
        var state = new ResolverState(phase, declarations, refusals);
        var before = refusals.Count;
        foreach (var unit in program.Stdlib)
        {
            sink.Within(unit.Id, () => ItemNames.File(state, unit));
        }

        foreach (var name in Needed.Where(name => declarations.Named(name, HirSide.Stdlib) is null))
        {
            refusals.Refuse(types.Module.Span, types.Module.Name, $"no stdlib unit declares the type `{name}`",
                $"Declare `{name}` in Floor.ckh or Types.ck.", ErrorCodes.UnknownType);
        }

        if (refusals.Count > before)
        {
            return false;
        }

        foreach (var file in program.Files)
        {
            sink.Within(file.Id, () => ItemNames.File(state, file));
        }

        if (program.Config is { } config)
        {
            ItemNames.Config(state, config, declarations.Project);
        }

        program.Seal(phase);
        return true;
    }
}
