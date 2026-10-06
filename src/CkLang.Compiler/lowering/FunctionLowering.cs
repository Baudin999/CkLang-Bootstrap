using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers one checked function's statements to blocks of IR. Every local and every temporary gets its own slot in
/// the function's region, and the layout layer places them.
/// </summary>
public sealed class FunctionLowering : IStatementVisitor
{
    private const string WhileHead = "while_head";
    private const string WhileGuard = "while_guard";
    private const string WhileExceeded = "while_exceeded";
    private const string WhileBody = "while_body";
    private const string WhileExit = "while_exit";

    private readonly IrBuilder _builder;
    private readonly Dictionary<LetStatement, IrSlot> _slots = new(ReferenceEqualityComparer.Instance);
    private readonly CheckedProgram _program;
    private readonly Words _words;
    private readonly LiteralWriter _literals;
    private readonly ExpressionLowering _expressions;

    /// <summary>Creates the parts: a literal is written by the writer, and anything else lowered by the expressions.</summary>
    private FunctionLowering(CheckedProgram program, Layouts layouts)
    {
        _program = program;
        _builder = new IrBuilder(program.Int);
        _words = new Words(_builder, layouts, program.Known);
        _literals = new LiteralWriter(_builder, _words, layouts, program, Lower);
        _expressions = new ExpressionLowering(_builder, _slots, program, layouts, _words, _literals);
    }

    public static IrFunction Lower(string symbol, FnDecl fn, CheckedProgram program, Layouts layouts)
    {
        var lowering = new FunctionLowering(program, layouts);
        lowering.LowerBody(fn);
        return lowering._builder.Finish(symbol, fn.Name.Text, layouts);
    }

    public void VisitLet(LetStatement let)
    {
        var type = _program.Lets.Of(let);
        var slot = _builder.NewSlot(type, let.Name.Text);
        _literals.WriteInto(IrPlace.Of(slot), type, let.Value);
        _slots[let] = slot;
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

    /// <summary>The value a function returns travels in a register, so only a scalar result lowers yet.</summary>
    private void LowerBody(FnDecl fn)
    {
        var body = fn.Body ?? throw new InvalidOperationException("the checker let through a function without a body");
        var tail = body.Tail ?? throw new InvalidOperationException("the checker let through a body without a value");
        LowerStatements(body.Statements);
        var returns = _program.Types.Of(tail);
        if (!returns.IsScalar)
        {
            throw new DiagnosticException(tail.File, tail.Span, $"a function that returns {returns} does not lower to native code yet",
                "A result is copied out of the callee's region, which this compiler does not do yet; return an Int.");
        }

        _builder.Seal(new IrReturn(Word(tail)));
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
