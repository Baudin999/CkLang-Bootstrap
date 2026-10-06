using CkLang.Compiler.Checker;
using CkLang.Compiler.Flow;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers one checked function to blocks of IR, and owns its calls. Every scalar parameter, local and temporary gets a
/// slot in the function's region, and the layout layer places them; a temporary dies with the statement it was made
/// in. A call lowers the way flow decided: folded, it is its constant; substituted, its leaf's expression lowers here
/// with each parameter read as its argument. Otherwise it binds once, every argument before any parameter: inlined,
/// its callee's body lowers here under that binding, its parameters and locals named after the inline instance, as in
/// `first#1.n`; wrapped, it enters the specialization of that binding.
/// </summary>
public sealed class FunctionLowering : IStatementVisitor
{
    private const string WhileHead = "while_head";
    private const string WhileGuard = "while_guard";
    private const string WhileExceeded = "while_exceeded";
    private const string WhileBody = "while_body";
    private const string WhileExit = "while_exit";
    private const string CallReturn = "call_return";

    private readonly IrBuilder _builder;
    private readonly Dictionary<Node, LoweredValue> _locals = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<Node, LoweredValue> _results = new(ReferenceEqualityComparer.Instance);
    private readonly CheckedProgram _program;
    private readonly NodeTable<CallExpression, CallDecision> _flow;
    private readonly Specializations _specializations;
    private readonly Words _words;
    private readonly LiteralWriter _literals;
    private readonly ExpressionLowering _expressions;
    private readonly BranchLowering _branches;
    private readonly CallScope _scope = new();

    /// <summary>
    /// Creates the parts: a literal is written by the writer, an `if` lowered by the branches, and anything else but a
    /// call by the expressions. The writer converts through the expressions, which are created after it.
    /// </summary>
    private FunctionLowering(string symbol, CheckedProgram program, NodeTable<CallExpression, CallDecision> flow, Layouts layouts,
        Specializations specializations)
    {
        _program = program;
        _flow = flow;
        _specializations = specializations;
        _builder = new IrBuilder(program.Int, symbol);
        _words = new Words(_builder, layouts, program.Known);
        _literals = new LiteralWriter(_builder, _words, layouts, program, (value, type) => _expressions!.Converted(value, type),
            (call, destination) => Call(call, destination));
        _branches = new BranchLowering(_builder, _words, _literals, program, Lower, LowerStatements);
        _expressions = new ExpressionLowering(_builder, Name, program, layouts, _words, _literals, call => Call(call, null),
            _branches.Value);
    }

    /// <summary>
    /// <paramref name="fn"/> under the symbol and region name of one specialization, its parameters bound first by
    /// <paramref name="binding"/>, which a function nothing calls has none of.
    /// </summary>
    public static IrFunction Lower(string symbol, string name, FnDecl fn, CallBinding? binding, CheckedProgram program,
        NodeTable<CallExpression, CallDecision> flow, Layouts layouts, Specializations specializations)
    {
        var lowering = new FunctionLowering(symbol, program, flow, layouts, specializations);
        var parameters = lowering.BindParameters(fn, binding);
        lowering.LowerBody(fn, binding?.Result);
        return lowering._builder.Finish(name, layouts, [.. parameters.Select(parameter => parameter.Place)]);
    }

    /// <summary>A local the body's tail names is the result's destination itself, and takes no slot of its own.</summary>
    public void VisitLet(LetStatement let)
    {
        var type = _program.Stored.Of(let);
        var place = _results.Remove(let, out var result) ? result.Place : IrPlace.Of(_builder.NewSlot(type, $"{_scope.Prefix}{let.Name.Text}"));
        _literals.WriteInto(place, type, let.Value);
        _locals[let] = new LoweredValue(place, type);
    }

    /// <summary>
    /// The value is computed first, into a temporary when it is a literal, so a value that reads the place it
    /// writes reads it whole. `xs[i] with mut v` may append: i at the live length grows the list by one.
    /// </summary>
    public void VisitWithMut(WithMutStatement write)
    {
        var type = _program.Types.Of(write.Target);
        var value = Lower(write.Value);
        var target = write.Target is IndexExpression index
            ? _expressions.Element(index, (at, length) => new IrReserveWrite(at, length.Place, length.Kind, length.Capacity))
            : Lower(write.Target);
        _words.Store(target.Place, type, value);
    }

    /// <summary>
    /// The loop counts its iterations. Before iteration N+1 begins it raises instead, which is how `while&lt;N&gt;`
    /// enforces its bound at run time.
    /// </summary>
    public void VisitWhile(WhileStatement loop)
    {
        var head = _builder.NewLabel(WhileHead);
        var guard = _builder.NewLabel(WhileGuard);
        var exceeded = _builder.NewLabel(WhileExceeded);
        var body = _builder.NewLabel(WhileBody);
        var exit = _builder.NewLabel(WhileExit);

        var counter = _builder.Constant(0);
        _builder.Seal(new IrJump(head));

        _builder.Start(head);
        _builder.Seal(new IrBranch(_words.AsWord(Lower(loop.Condition)), guard, exit));

        _builder.Start(guard);
        var within = _builder.NewWord();
        _builder.Emit(new IrLeaf(FloorLeaves.SignedLess, _builder.WordType, within, counter, _builder.Constant(_program.Bounds.Of(loop))));
        _builder.Seal(new IrBranch(within, body, exceeded));

        _builder.Start(exceeded);
        _builder.Seal(new IrRaise(IrRaiseKind.IterationBoundExceeded));

        _builder.Start(body);
        _builder.Emit(new IrLeaf(FloorLeaves.Add, _builder.WordType, counter, counter, _builder.Constant(1)));
        _branches.Valueless(loop.Body);
        _builder.Seal(new IrJump(head));

        _builder.Start(exit);
    }

    public void VisitIf(IfStatement statement) => _branches.Statement(statement.If);

    /// <summary>
    /// A scalar result travels in a register as a word. A record or list result is written into the destination
    /// <paramref name="result"/> of the binding instead.
    /// </summary>
    private void LowerBody(FnDecl fn, LoweredValue? result)
    {
        if (result is { Stored.IsScalar: false } destination)
        {
            LowerInto(fn, destination);
            _builder.Seal(new IrReturn(null));
            return;
        }

        LowerStatements(fn.Body!.Statements);
        _builder.Seal(new IrReturn(_words.AsWord(Lower(fn.Body.Tail!))));
    }

    /// <summary>
    /// The body of <paramref name="fn"/>, its tail written into <paramref name="result"/>, which it answers. A record
    /// or list tail that names a local of the body is never written: that local is the destination from its `let` on.
    /// </summary>
    private LoweredValue LowerInto(FnDecl fn, LoweredValue result)
    {
        var tail = fn.Body!.Tail!;
        var local = !result.Stored.IsScalar && ExpectedLiterals.Unwrap(tail) is NameExpression name
            ? _program.Names.Of(name) as LetStatement
            : null;
        if (local is not null)
        {
            _results[local] = result;
        }

        LowerStatements(fn.Body.Statements);
        if (local is null)
        {
            _literals.WriteInto(result.Place, result.Stored, tail);
        }

        return result;
    }

    /// <summary>
    /// A call whose record or list result has a <paramref name="destination"/> writes there. An inlined or wrapped call
    /// binds every argument before any parameter, so an argument that calls the same callee binds its own.
    /// </summary>
    private LoweredValue Call(CallExpression call, LoweredValue? destination)
    {
        var decision = _flow.Of(call);
        var callee = _program.Callee(call);
        if (decision.Folds is { } value)
        {
            return _builder.Word(_builder.Constant(value));
        }

        if (decision.Kind == CallKind.Substitute)
        {
            return Substitute(callee, call, decision.Slots, destination);
        }

        var result = Result(callee, destination);
        var arguments = callee.Signature.Parameters.Parameters.Zip(_program.Arguments(call),
            (parameter, argument) => _expressions.Converted(argument, _program.Stored.Of(parameter)));
        var binding = new CallBinding([.. arguments], result);
        return decision.Kind == CallKind.Wrap ? Wrap(call, callee, binding) : Inline(callee, binding);
    }

    /// <summary>
    /// The leaf's expression at the call, each parameter it reads lowering its argument there, in the caller's scope,
    /// never the leaf's. A parameter in <paramref name="slots"/> is bound once, at the call, as in `double#1.x`.
    /// </summary>
    private LoweredValue Substitute(FnDecl callee, CallExpression call, IReadOnlySet<Parameter> slots, LoweredValue? destination)
    {
        var prefix = _scope.Next(callee.Name.Text);
        var reads = callee.Signature.Parameters.Parameters
            .Zip(_program.Arguments(call), (parameter, argument) => KeyValuePair.Create<Node, Func<LoweredValue>>(parameter,
                slots.Contains(parameter)
                    ? Slot(prefix, parameter, argument)
                    : _scope.Later(() => _expressions.Converted(argument, _program.Stored.Of(parameter)))))
            .ToList();
        var returns = _program.Results.Of(callee);
        return _scope.Within(prefix, reads, () => returns.IsScalar
            ? _expressions.Converted(callee.Body!.Tail!, returns)
            : LowerInto(callee, Result(callee, destination)));
    }

    private Func<LoweredValue> Slot(string prefix, Parameter parameter, Expression argument)
    {
        var value = _expressions.Converted(argument, _program.Stored.Of(parameter));
        var bound = Parameter(prefix, parameter, value);
        WriteScalars([bound], [value]);
        return () => bound;
    }

    /// <summary>
    /// Where a call's result goes: a word for a scalar, which a wrapped callee returns in a register; for a record or
    /// list the caller's <paramref name="destination"/>, or else a slot of the result's type.
    /// </summary>
    private LoweredValue Result(FnDecl callee, LoweredValue? destination)
    {
        var returns = _program.Results.Of(callee);
        return returns.IsScalar
            ? _builder.Word(_builder.NewWord())
            : destination ?? new LoweredValue(IrPlace.Of(_builder.NewSlot(returns, null)), returns);
    }

    /// <summary>
    /// <paramref name="parameter"/> bound in the instance <paramref name="prefix"/>: a record or list to the place of
    /// its <paramref name="argument"/>, never copied, and a scalar to a slot of its own.
    /// </summary>
    private LoweredValue Parameter(string prefix, Parameter parameter, LoweredValue? argument)
    {
        var type = _program.Stored.Of(parameter);
        var place = argument is { } bound && !type.IsScalar
            ? bound.Place
            : IrPlace.Of(_builder.NewSlot(type, $"{prefix}{parameter.Name.Text}"));
        return new LoweredValue(place, type);
    }

    private IReadOnlyList<LoweredValue> BindParameters(FnDecl fn, CallBinding? binding) =>
    [
        .. fn.Signature.Parameters.Parameters.Select((parameter, index) =>
            _locals[parameter] = Parameter(_scope.Prefix, parameter, binding?.Parameters[index])),
    ];

    /// <summary>The callee's body at the call, its tail written into the result's destination.</summary>
    private LoweredValue Inline(FnDecl callee, CallBinding binding) =>
        _scope.Within(_scope.Next(callee.Name.Text), [], () =>
        {
            WriteScalars(BindParameters(callee, binding), binding.Parameters);
            return LowerInto(callee, binding.Result);
        });

    /// <summary>
    /// A call into the specialization of this binding, its scalars written into the specialization's parameter slots.
    /// A record or list result the specialization writes into the destination itself.
    /// </summary>
    private LoweredValue Wrap(CallExpression call, FnDecl callee, CallBinding binding)
    {
        var function = _specializations.Enter(call, callee, binding);
        WriteScalars(callee.Signature.Parameters.Parameters.Zip(function.Parameters,
            (parameter, place) => new LoweredValue(place, _program.Stored.Of(parameter))), binding.Parameters);
        var after = _builder.NewLabel(CallReturn);
        _builder.Seal(new IrCall(function.Symbol, binding.Result.Stored.IsScalar ? binding.Result.Place.Slot : null, after));
        _builder.Start(after);
        return binding.Result;
    }

    /// <summary>Each scalar argument written into its parameter's slot; a record or list parameter is its argument's place.</summary>
    private void WriteScalars(IEnumerable<LoweredValue> parameters, IEnumerable<LoweredValue> arguments)
    {
        foreach (var (parameter, argument) in parameters.Zip(arguments).Where(pair => pair.First.Stored.IsScalar))
        {
            _words.Store(parameter.Place, parameter.Stored, argument);
        }
    }

    /// <summary>A name reads the argument of a substituted leaf's parameter, or else the value of its `let` or parameter.</summary>
    private LoweredValue Name(NameExpression name)
    {
        var declaration = _program.Names.Of(name);
        return _scope.Read(declaration) ?? _locals[declaration];
    }

    private LoweredValue Lower(Expression expression) => _expressions.Lower(expression);

    private void LowerStatements(IEnumerable<Statement> statements)
    {
        foreach (var statement in statements)
        {
            var mark = _builder.Mark;
            statement.Accept(this);
            _builder.Release(mark);
        }
    }
}
