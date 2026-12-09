using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// The pass that resolves every name of one compile's HIR before any type is known: the stdlib's units once, then each
/// project's files over them. It writes into each node that bears a name the <see cref="Symbol"/> it refers to: the
/// declaring node where the scope settles it, an open symbol where only types can, and a refusal where it names nothing
/// or a table holds it twice. It reports every refusal and goes on, and seals its slots when it ends, so the checker
/// reads them sealed.
/// </summary>
public static class NameResolver
{
    /// <summary>The one shape of the stdlib's Option, which a read of a slot and an await answer.</summary>
    private const string OptionShape = $"data {LanguageNames.Option}<T> {{ | Some<T> | None }}";

    private const string OptionHelp = $"Declare it in Types.ck, as `{OptionShape}`.";

    /// <summary>
    /// What resolving the stdlib's program settled, which every project's resolution starts from: the names every file
    /// sees, and the state its names read.
    /// </summary>
    public sealed record Resolved(Declarations Declarations, ResolverState State);

    /// <summary>
    /// Resolves every name of <paramref name="program"/>, the stdlib's, and reports each refusal into <paramref
    /// name="sink"/> as it meets it. The types of <see cref="LanguageNames.All"/> and the Option the language answers
    /// with come before any name a unit writes: a stdlib that declares one nowhere, or of another kind, is refused
    /// once, at <paramref name="types"/>, the unit that declares them, and no unit that names it is read over it, so no
    /// refusal follows from that one. When a refusal is placed in a unit, a declaration's, a language type's or a
    /// name's, this answers null, and the phase is not sealed: nothing reads a program over a refused stdlib.
    /// </summary>
    public static Resolved? Stdlib(HirProgram program, HirFile types, ErrorSink sink)
    {
        var phase = program.Begin(HirPass.Resolve);
        var refusals = new Refusals(sink);
        var declarations = Declarations.Of(program, phase, refusals);
        var state = new ResolverState(phase, declarations, refusals);
        foreach (var name in LanguageNames.All)
        {
            Require(refusals, types, name, declarations.Named(name, HirSide.Stdlib));
        }

        RequireOption(refusals, types, declarations.Named(LanguageNames.Option, HirSide.Stdlib));

        if (refusals.AnyIn(program.Stdlib))
        {
            return null;
        }

        Files(state, program.Stdlib, sink);
        if (refusals.AnyIn(program.Stdlib))
        {
            return null;
        }

        program.Seal(phase);
        return new Resolved(declarations, state);
    }

    /// <summary>
    /// Resolves every name of <paramref name="program"/>, a project's, over <paramref name="stdlib"/>, what resolving
    /// the stdlib it extends settled: the stdlib's units it builds itself, then its files. Reports each refusal into
    /// <paramref name="sink"/> as it meets it, then seals its phase: a project the resolver refuses names of is read
    /// on, for the check to go on from. When a refusal is placed in one of its stdlib units, this answers false, and
    /// the phase is not sealed: nothing reads a program over a refused stdlib.
    /// </summary>
    public static bool Project(HirProgram program, Resolved stdlib, ErrorSink sink)
    {
        var phase = program.Begin(HirPass.Resolve);
        var refusals = new Refusals(sink);
        var declarations = Declarations.Extend(stdlib.Declarations, program, phase, refusals);
        var state = stdlib.State.Extend(phase, declarations, refusals);
        Files(state, program.Units, sink);
        if (refusals.AnyIn(program.Units))
        {
            return false;
        }

        Files(state, program.Files, sink);
        program.Seal(phase);
        return true;
    }

    /// <summary>
    /// Resolves every name of <paramref name="files"/>, one side's: each is opened first, so a path in any of them may
    /// follow an alias another declares before that one is resolved.
    /// </summary>
    private static void Files(ResolverState state, IReadOnlyList<HirFile> files, ErrorSink sink)
    {
        var opened = new List<ItemNames>();
        foreach (var file in files)
        {
            opened.Add(ItemNames.Open(state, file));
        }

        for (var index = 0; index < files.Count; index++)
        {
            sink.Within(files[index].Id, opened[index].Resolve);
        }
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

        refusals.Refuse(types.Module.Span, types.Module.Name, $"the stdlib's `{name}` is neither an alias nor a leaf", help, ErrorCodes.LanguageItemOfAnotherKind);
    }

    /// <summary>
    /// Refuses at <paramref name="types"/> a stdlib whose <paramref name="declared"/>, the type it names `Option`, is
    /// missing, or no `data Option&lt;T&gt; { | Some&lt;T&gt; | None }`: a data type of one type parameter whose first
    /// variant holds one value and whose second holds none. A read of a slot and an await answer it.
    /// </summary>
    private static void RequireOption(Refusals refusals, HirFile types, Symbol? declared)
    {
        if (declared is null)
        {
            refusals.Refuse(types.Module.Span, types.Module.Name, $"no stdlib unit declares `{OptionShape}`", OptionHelp, ErrorCodes.UnknownType);
            return;
        }

        if (declared is not DataSymbol { Data.Head.Generics.Parameters: [_], Variants: [var some, var none] })
        {
            OptionOfAnotherKind(refusals, types);
            return;
        }

        if (!HoldsOne(some))
        {
            OptionOfAnotherKind(refusals, types);
            return;
        }

        if (!HoldsNone(none))
        {
            OptionOfAnotherKind(refusals, types);
        }
    }

    /// <summary>Refuses at <paramref name="types"/> a stdlib whose `Option` is of another shape than <see cref="OptionShape"/>.</summary>
    private static void OptionOfAnotherKind(Refusals refusals, HirFile types) => refusals.Refuse(types.Module.Span, types.Module.Name,
        $"the stdlib's `{LanguageNames.Option}` is not `{OptionShape}`", OptionHelp, ErrorCodes.LanguageItemOfAnotherKind);

    /// <summary>Whether <paramref name="variant"/> holds one value, as `Some&lt;T&gt;`.</summary>
    private static bool HoldsOne(VariantSymbol variant) => variant.Variant is { Fields: null, Head.Generics.Parameters: [_] };

    /// <summary>Whether <paramref name="variant"/> holds no value, as `None`.</summary>
    private static bool HoldsNone(VariantSymbol variant) => variant.Variant.Head.Generics is null && variant.Fields.Count == 0;
}
