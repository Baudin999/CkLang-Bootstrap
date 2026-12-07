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
public sealed class ClosureConversion
    : IMirStatementVisitor<MirStatement>, IMirRvalueVisitor<MirRvalue>, IMirOperandVisitor<MirOperand>, IMirStepVisitor<MirStep>,
        IMirTerminatorVisitor<MirTerminator>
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
        var blocks = function.Blocks.Select(Block).ToList();
        return function with { Locals = [.. _locals], Parameters = parameters, Blocks = blocks };
    }

    /// <summary><paramref name="block"/> with its statements and its terminator rewritten over the locals as they are now.</summary>
    private MirBlock Block(MirBlock block)
    {
        var statements = block.Statements.Select(statement => statement.Accept(this)).ToList();
        var terminator = block.Terminator.Accept(this);
        return block with { Statements = statements, Terminator = terminator };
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
                words.Add(Declare(new MirLocalDeclaration(capture, null, _types[capture].Name, declaration.Source, declaration.Source)));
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
    private MirLocal Local(MirLocal local)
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

    private MirPlace Place(MirPlace place) => place with { Local = Local(place.Local), Steps = [.. place.Steps.Select(step => step.Accept(this))] };

    private IReadOnlyList<MirOperand> Operands(IReadOnlyList<MirOperand> operands) => [.. operands.Select(operand => operand.Accept(this))];

    private MirCompare Compare(MirCompare compare) => compare with { Left = compare.Left.Accept(this), Right = compare.Right.Accept(this) };

    public MirStatement VisitAssign(MirAssign assign) => assign with { Target = Local(assign.Target), Value = assign.Value.Accept(this) };

    public MirStatement VisitCheckFits(MirCheckFits check) => check with { Value = check.Value.Accept(this) };

    public MirStatement VisitPut(MirPut put) => put with { Target = Place(put.Target), Value = put.Value.Accept(this) };

    public MirStatement VisitCopy(MirCopy copy) => copy with { From = Place(copy.From), To = Place(copy.To) };

    public MirStatement VisitZero(MirZero zero) => zero with { List = Place(zero.List) };

    public MirStatement VisitCheckBound(MirCheckBound check) => check with { Slot = (MirIndex)check.Slot.Accept(this) };

    public MirStatement VisitMark(MirMark mark) => mark with { List = Place(mark.List), Slot = mark.Slot.Accept(this) };

    public MirStatement VisitOccupy(MirOccupy occupy) => occupy with { List = Place(occupy.List) };

    public MirRvalue VisitUse(MirUse use) => use with { Operand = use.Operand.Accept(this) };

    public MirRvalue VisitLeaf(MirLeaf leaf) => leaf with { Arguments = Operands(leaf.Arguments) };

    public MirRvalue VisitFloat(MirFloat number) => number with { Arguments = Operands(number.Arguments) };

    public MirRvalue VisitToFloat(MirToFloat conversion) => conversion with { Value = conversion.Value.Accept(this) };

    public MirRvalue VisitLoad(MirLoad load) => load with { Source = Place(load.Source) };

    public MirRvalue VisitAddress(MirAddress address) => address with { Of = Place(address.Of) };

    public MirRvalue VisitStaticAddress(MirStaticAddress address) => address;

    public MirRvalue VisitFirstEmpty(MirFirstEmpty first) => first with { List = Place(first.List) };

    public MirRvalue VisitFilled(MirFilled filled) => filled with { List = Place(filled.List), Slot = filled.Slot.Accept(this) };

    public MirOperand VisitRead(MirRead read) => read with { Local = Local(read.Local) };

    public MirOperand VisitConstant(MirConstant constant) => constant;

    public MirOperand VisitLoaded(MirLoaded loaded) => loaded with { Place = Place(loaded.Place) };

    /// <summary>A closure is only a call's argument, which <see cref="Words"/> spreads.</summary>
    public MirOperand VisitClosure(MirClosure closure) => throw new InvalidOperationException("compiler bug: a closure is read where no call passes it");

    public MirStep VisitField(MirField field) => field;

    public MirStep VisitVariant(MirVariant variant) => variant;

    public MirStep VisitTag(MirTag tag) => tag;

    public MirStep VisitIndex(MirIndex index) => index with { Index = index.Index.Accept(this) };

    public MirStep VisitDeref(MirDeref deref) => deref;

    public MirTerminator VisitGoto(MirGoto jump) => jump;

    public MirTerminator VisitBranch(MirBranch branch) => branch with { Test = Compare(branch.Test) };

    public MirTerminator VisitReturn(MirReturn ret) => ret with { Value = ret.Value?.Accept(this) };

    public MirTerminator VisitRaise(MirRaise raise) => raise;

    public MirTerminator VisitOutput(MirOutput output) => output with { Address = output.Address.Accept(this), Count = output.Count.Accept(this) };

    /// <summary>A call passes the words of each closure among its arguments in its place, and writes its destination as it is now.</summary>
    public MirTerminator VisitCall(MirCall call)
    {
        var destination = call.Destination is { } local ? Local(local) : (MirLocal?)null;
        return call with { Arguments = [.. call.Arguments.SelectMany(Words)], Destination = destination };
    }
}
