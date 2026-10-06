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
    private readonly CallScope _scope = new();
    private readonly LeafSubstitution _substitution;

    /// <summary>Creates the parts: a literal is written by the writer, and anything but a call lowered by the expressions.</summary>
    private FunctionLowering(string symbol, CheckedProgram program, NodeTable<CallExpression, CallDecision> flow, Layouts layouts,
        Specializations specializations)
    {
        _program = program;
        _flow = flow;
        _specializations = specializations;
        _builder = new IrBuilder(program.Int, symbol);
        _words = new Words(_builder, layouts, program.Known);
        _literals = new LiteralWriter(_builder, _words, layouts, program, Lower, (call, destination) => Call(call, destination));
        _expressions = new ExpressionLowering(_builder, Name, program, layouts, _words, _literals, call => Call(call, null));
        _substitution = new LeafSubstitution(_builder, _words, _literals, program, _scope, Lower);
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
        return lowering._builder.Finish(name, layouts, parameters);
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
        _builder.Seal(new IrBranch(Word(loop.Condition), guard, exit));

        _builder.Start(guard);
        var within = _builder.NewWord();
        _builder.Emit(new IrLess(within, counter, _builder.Constant(_program.Bounds.Of(loop))));
        _builder.Seal(new IrBranch(within, body, exceeded));

        _builder.Start(exceeded);
        _builder.Seal(new IrRaise(IrRaiseKind.IterationBoundExceeded));

        _builder.Start(body);
        _builder.Emit(new IrAdd(counter, counter, _builder.Constant(1)));
        LowerStatements(loop.Body.Statements);
        _builder.Seal(new IrJump(head));

        _builder.Start(exit);
    }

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
        _builder.Seal(new IrReturn(Word(fn.Body.Tail!)));
    }

    /// <summary>
    /// The body of <paramref name="fn"/>, its tail written into <paramref name="result"/>. A record or list tail that
    /// names a local of the body is never written: that local is the destination from its `let` on.
    /// </summary>
    private void LowerInto(FnDecl fn, LoweredValue result)
    {
        var tail = fn.Body!.Tail!;
        var local = result.Stored.IsScalar ? null : TailLocal(tail);
        if (local is not null)
        {
            _results[local] = result;
        }

        LowerStatements(fn.Body.Statements);
        if (local is null)
        {
            _literals.WriteInto(result.Place, result.Stored, tail);
        }
    }

    private LetStatement? TailLocal(Expression tail) =>
        ExpectedLiterals.Unwrap(tail) is NameExpression name ? _program.Names.Of(name) as LetStatement : null;

    /// <summary>A call whose record or list result has a <paramref name="destination"/> writes there.</summary>
    private LoweredValue Call(CallExpression call, LoweredValue? destination)
    {
        var decision = _flow.Of(call);
        var callee = decision.Site.Callee;
        if (decision.Substitution is { } substitution)
        {
            return substitution.Folds is { } value
                ? _builder.Word(_builder.Constant(value))
                : _substitution.Lower(callee, call, substitution, destination);
        }

        var binding = Bind(callee, call, destination);
        return decision.Specialization is { } name ? Wrap(call, callee, name, binding) : Inline(callee, binding);
    }

    /// <summary>
    /// Every argument, converted to its parameter's type, before any parameter is bound, so an argument that calls the
    /// same callee binds its own. The result's destination is a word for a scalar, which a wrapped callee returns in a
    /// register; for a record or list it is the caller's <paramref name="destination"/>, or else a slot of the
    /// result's type.
    /// </summary>
    private CallBinding Bind(FnDecl callee, CallExpression call, LoweredValue? destination)
    {
        var parameters = callee.Signature.Parameters.Parameters.Zip(call.Arguments, (parameter, argument) =>
            _words.Convert(argument.Value, Lower(argument.Value), _program.Types.Of(argument.Value), _program.Stored.Of(parameter)));
        var returns = _program.Results.Of(callee);
        var result = returns.IsScalar
            ? _builder.Word(_builder.NewWord())
            : destination ?? new LoweredValue(IrPlace.Of(_builder.NewSlot(returns, null)), returns);
        return new CallBinding([.. parameters], result);
    }

    /// <summary>
    /// Binds each parameter of <paramref name="fn"/> in the local map and answers its place: the caller's place its
    /// binding names for a record or list, else a slot of this region of its own.
    /// </summary>
    private IReadOnlyList<IrPlace> BindParameters(FnDecl fn, CallBinding? binding) =>
    [
        .. fn.Signature.Parameters.Parameters.Select((parameter, index) =>
        {
            var type = _program.Stored.Of(parameter);
            var place = binding is { } bound && !type.IsScalar
                ? bound.Parameters[index].Place
                : IrPlace.Of(_builder.NewSlot(type, $"{_scope.Prefix}{parameter.Name.Text}"));
            _locals[parameter] = new LoweredValue(place, type);
            return place;
        }),
    ];

    /// <summary>The callee's body at the call, its tail written into the result's destination.</summary>
    private LoweredValue Inline(FnDecl callee, CallBinding binding)
    {
        return _scope.Within(_scope.Next(callee.Name.Text), [], () =>
        {
            WriteScalars(callee, BindParameters(callee, binding), binding);
            LowerInto(callee, binding.Result);
            return binding.Result;
        });
    }

    /// <summary>
    /// A call into the specialization of this binding, its scalars written into the specialization's parameter slots.
    /// A record or list result the specialization writes into the destination itself.
    /// </summary>
    private LoweredValue Wrap(CallExpression call, FnDecl callee, string name, CallBinding binding)
    {
        var function = _specializations.Enter(call, callee, name, binding);
        WriteScalars(callee, function.Parameters, binding);
        var after = _builder.NewLabel(CallReturn);
        _builder.Seal(new IrCall(function.Symbol, binding.Result.Stored.IsScalar ? binding.Result.Place.Slot : null, after));
        _builder.Start(after);
        return binding.Result;
    }

    private void WriteScalars(FnDecl callee, IReadOnlyList<IrPlace> places, CallBinding binding)
    {
        var types = callee.Signature.Parameters.Parameters.Select(_program.Stored.Of).ToList();
        foreach (var index in Enumerable.Range(0, places.Count).Where(index => types[index].IsScalar))
        {
            _words.Store(places[index], types[index], binding.Parameters[index]);
        }
    }

    /// <summary>A name reads the argument of a substituted leaf's parameter, or else the value of its `let` or parameter.</summary>
    private LoweredValue Name(NameExpression name)
    {
        var declaration = _program.Names.Of(name);
        return _scope.Read(declaration)
            ?? (_locals.TryGetValue(declaration, out var value)
                ? value
                : throw new InvalidOperationException($"`{name.Name.Text}` is read before its `let` lowered"));
    }

    private IrSlot Word(Expression expression) => _words.AsWord(Lower(expression));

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
