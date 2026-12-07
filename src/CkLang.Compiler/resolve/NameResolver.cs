using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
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
    /// <summary>
    /// The types the stdlib declares for every program: `Int`, the type an integer literal takes, `Bool` and `Char`.
    /// </summary>
    private static readonly string[] Needed = [IntegerType.IntName, BoolType.BoolName, CharType.CharName];

    /// <summary>
    /// Resolves every name of <paramref name="program"/>, and reports each refusal into <paramref name="sink"/> as it
    /// meets it. The stdlib's units come first, and a program is read only over a stdlib that holds: when a refusal is
    /// placed in a unit, a declaration's or a name's, or the stdlib declares a type of <see cref="Needed"/> as no alias
    /// and no leaf, refused at <paramref name="types"/>, the unit that declares them, no file of the program is
    /// resolved, and this answers false. The phase is not sealed then: nothing reads a program over a refused stdlib.
    /// </summary>
    public static bool Resolve(HirProgram program, HirFile types, ErrorSink sink)
    {
        var phase = program.Begin(HirPass.Resolve);
        var refusals = new Refusals(sink);
        var declarations = Declarations.Of(program, phase, refusals);
        var state = new ResolverState(phase, declarations, refusals);
        foreach (var unit in program.Stdlib)
        {
            sink.Within(unit.Id, () => ItemNames.File(state, unit));
        }

        foreach (var name in Needed)
        {
            Require(refusals, types, name, declarations.Named(name, HirSide.Stdlib));
        }

        if (refusals.AnyIn(program.Stdlib))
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

    /// <summary>
    /// Refuses at <paramref name="types"/> a stdlib whose <paramref name="declared"/>, the type it names
    /// <paramref name="name"/>, is missing, or no alias and no leaf.
    /// </summary>
    private static void Require(Refusals refusals, HirFile types, string name, Symbol? declared)
    {
        if (declared is AliasSymbol or LeafSymbol)
        {
            return;
        }

        var help = $"Declare `{name}` in Floor.ckh or Types.ck, as an alias or a leaf.";
        if (declared is null)
        {
            refusals.Refuse(types.Module.Span, types.Module.Name, $"no stdlib unit declares the type `{name}`", help, ErrorCodes.UnknownType);
            return;
        }

        refusals.Refuse(types.Module.Span, types.Module.Name, $"the stdlib's `{name}` is neither an alias nor a leaf", help, ErrorCodes.UnknownType);
    }
}
