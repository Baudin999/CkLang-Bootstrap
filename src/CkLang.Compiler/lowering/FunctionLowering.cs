using CkLang.Compiler.Checker;
using CkLang.Compiler.Flow;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers one checked function to blocks of IR. Every parameter, local and temporary gets its own slot in the
/// function's region, and the layout layer places them. A call flow inlines lowers its callee's body here, the
/// callee's parameters and locals slots of this region named after the callee.
/// </summary>
public sealed class FunctionLowering : IStatementVisitor
{
    private const string WhileHead = "while_head";
    private const string WhileGuard = "while_guard";
    private const string WhileExceeded = "while_exceeded";
    private const string WhileBody = "while_body";
    private const string WhileExit = "while_exit";

    /// <summary>Joins an inlined callee's name to its parameter's or local's, as in `double.x`.</summary>
    private const string InlinedJoiner = ".";

    private readonly IrBuilder _builder;
    private readonly Dictionary<Node, LoweredValue> _locals = new(ReferenceEqualityComparer.Instance);
    private readonly CheckedProgram _program;
    private readonly Words _words;
    private readonly LiteralWriter _literals;
    private readonly ExpressionLowering _expressions;
    private string _inlined = string.Empty;

    /// <summary>Creates the parts: a literal is written by the writer, and anything else lowered by the expressions.</summary>
    private FunctionLowering(CheckedProgram program, FlowPlan flow, Layouts layouts, Specializations specializations)
    {
        _program = program;
        _builder = new IrBuilder(program.Int);
        _words = new Words(_builder, layouts, program.Known);
        _literals = new LiteralWriter(_builder, _words, layouts, program, Lower);
        _expressions = new ExpressionLowering(_builder, _locals, program, layouts, _words, _literals, flow, specializations, Inline);
    }

    /// <summary><paramref name="fn"/> under the symbol and region name of one specialization, its parameters first in its region.</summary>
    public static IrFunction Lower(string symbol, string name, FnDecl fn, CheckedProgram program, FlowPlan flow, Layouts layouts,
        Specializations specializations)
    {
        var lowering = new FunctionLowering(program, flow, layouts, specializations);
        var parameters = new List<IrSlot>();
        foreach (var parameter in fn.Signature.Parameters.Parameters)
        {
            var type = program.Stored.Of(parameter);
            var slot = lowering._builder.NewSlot(type, parameter.Name.Text);
            lowering._locals[parameter] = new LoweredValue(IrPlace.Of(slot), type);
            parameters.Add(slot);
        }

        lowering.LowerBody(fn);
        return lowering._builder.Finish(symbol, name, layouts, parameters);
    }

    public void VisitLet(LetStatement let)
    {
        var type = _program.Stored.Of(let);
        var slot = _builder.NewSlot(type, $"{_inlined}{let.Name.Text}");
        _literals.WriteInto(IrPlace.Of(slot), type, let.Value);
        _locals[let] = new LoweredValue(IrPlace.Of(slot), type);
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

    /// <summary>The value a function returns travels in a register as a word; the checker lets only a scalar result through.</summary>
    private void LowerBody(FnDecl fn)
    {
        var body = fn.Body ?? throw new InvalidOperationException("the checker let through a function without a body");
        var tail = body.Tail ?? throw new InvalidOperationException("the checker let through a body without a value");
        LowerStatements(body.Statements);
        _builder.Seal(new IrReturn(Word(tail)));
    }

    /// <summary>
    /// The callee's body at the call. Each argument is written into its parameter's slot of this region the way a
    /// `let` writes its value, all of them before any parameter is bound, so an argument that inlines the same callee
    /// binds its own slots. The call's value is the body's.
    /// </summary>
    private LoweredValue Inline(FnDecl callee, IReadOnlyList<Expression> arguments)
    {
        var prefix = $"{callee.Name.Text}{InlinedJoiner}";
        var parameters = callee.Signature.Parameters.Parameters;
        var values = parameters.Zip(arguments).Select(pair =>
        {
            var type = _program.Stored.Of(pair.First);
            var slot = _builder.NewSlot(type, $"{prefix}{pair.First.Name.Text}");
            _literals.WriteInto(IrPlace.Of(slot), type, pair.Second);
            return new LoweredValue(IrPlace.Of(slot), type);
        }).ToList();
        foreach (var (parameter, value) in parameters.Zip(values))
        {
            _locals[parameter] = value;
        }

        var outer = _inlined;
        _inlined = prefix;
        var body = callee.Body ?? throw new InvalidOperationException("the checker let through a function without a body");
        LowerStatements(body.Statements);
        var result = Lower(body.Tail ?? throw new InvalidOperationException("the checker let through a body without a value"));
        _inlined = outer;
        return result;
    }

    private IrSlot Word(Expression expression) => _words.AsWord(Lower(expression));

    private LoweredValue Lower(Expression expression) => _expressions.Lower(expression);

    private void LowerStatements(IEnumerable<Statement> statements)
    {
        foreach (var statement in statements)
        {
            statement.Accept(this);
        }
    }
}
