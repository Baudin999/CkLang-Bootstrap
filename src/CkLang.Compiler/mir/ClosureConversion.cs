using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The MIR pass that removes every function value. Before it, a parameter of type `Fn`, and a parameter of type `Fn`
/// a lambda captures, arrives in one local of a closure type, and a call passes a closure for it: a
/// <see cref="MirClosure"/> of what a lambda captures, or the local a closure arrived in, passed on. A call through a
/// parameter of type `Fn` runs the function passed for it, which the instance it is in names, and passes that local
/// among its arguments. After it, a closure is the words it carries, each a hidden argument after the words of the
/// parameters, in order: a capture's word or the address where it lies, and for a closure captured in turn, the words
/// that one carries. So a local of a closure type becomes one local for each word it carries, where it lay among the
/// locals, and every local after it moves up to make room; a closure that carries none takes no local and no argument.
/// </summary>
public sealed class ClosureConversion : MirRewriter
{
    private readonly TypeTable _types;
    private readonly List<MirLocalDeclaration> _locals = [];
    private readonly List<IReadOnlyList<MirLocal>> _spread = [];
    private readonly HashSet<MirLocal> _closures = [];

    private ClosureConversion(TypeTable types)
    {
        _types = types;
    }

    /// <summary><paramref name="program"/> with every closure spread into the words it carries.</summary>
    public static MirProgram Run(MirProgram program) =>
        program with { Functions = [.. program.Functions.Select(function => new ClosureConversion(program.Types).Function(function))] };

    /// <summary>The defect of a closure met after this pass, which spreads every one.</summary>
    public static InvalidOperationException Remaining() =>
        new("compiler bug: a closure outlived closure conversion, which spreads every one into the words it carries");

    private MirFunction Function(MirFunction function)
    {
        for (var index = 0; index < function.Locals.Count; index++)
        {
            var declaration = function.Locals[index];
            if (_types[declaration.Type] is ConcreteClosure closure)
            {
                _closures.Add(new MirLocal(index));
                _spread.Add(Spread(closure, declaration));
            }
            else
            {
                _spread.Add([Declare(declaration)]);
            }
        }

        var parameters = function.Parameters.SelectMany(parameter => _spread[parameter.Index]).ToList();
        var blocks = function.Blocks.Select(block => Block(block)).ToList();
        return function with { Locals = [.. _locals], Parameters = parameters, Blocks = blocks };
    }

    /// <summary>
    /// A local for each word <paramref name="closure"/> carries, in order, where <paramref name="declaration"/>, the
    /// local it arrived in, lay: a temporary of the capture's type, made for what that local was.
    /// </summary>
    private IReadOnlyList<MirLocal> Spread(ConcreteClosure closure, MirLocalDeclaration declaration)
    {
        var words = new List<MirLocal>();
        foreach (var capture in closure.Captures)
        {
            if (_types[capture] is ConcreteClosure inner)
            {
                words.AddRange(Spread(inner, declaration));
            }
            else
            {
                words.Add(Declare(new MirLocalDeclaration(capture, null, _types[capture].Name, declaration.Source, declaration.Source, Lowered: true)));
            }
        }

        return words;
    }

    private MirLocal Declare(MirLocalDeclaration declaration)
    {
        _locals.Add(declaration);
        return new MirLocal(_locals.Count - 1);
    }

    /// <summary>The local <paramref name="local"/> now is: a word, never a closure, which only a call's argument reads.</summary>
    protected override MirLocal Local(MirLocal local)
    {
        if (_closures.Contains(local))
        {
            throw new InvalidOperationException($"compiler bug: local {local.Index} holds a closure, which only a call passes");
        }

        return _spread[local.Index][0];
    }

    /// <summary>The words <paramref name="argument"/> passes: a closure's, spread, or the argument itself.</summary>
    private IEnumerable<MirOperand> Words(MirOperand argument)
    {
        if (argument is MirClosure closure)
        {
            return closure.Captures.SelectMany(Words);
        }

        if (argument is MirRead read && _closures.Contains(read.Local))
        {
            return _spread[read.Local.Index].Select(word => new MirRead(word));
        }

        return [argument.Accept(this)];
    }

    /// <summary>A closure is only a call's argument, which <see cref="Words"/> spreads.</summary>
    public override MirOperand VisitClosure(MirClosure closure) => throw new InvalidOperationException("compiler bug: a closure is read where no call passes it");

    /// <summary>A call passes the words of each closure among its arguments in its place, and writes its destination as it is now.</summary>
    public override MirTerminator VisitCall(MirCall call)
    {
        var destination = call.Destination is { } local ? Local(local) : (MirLocal?)null;
        return call with { Arguments = [.. call.Arguments.SelectMany(Words)], Destination = destination };
    }
}
