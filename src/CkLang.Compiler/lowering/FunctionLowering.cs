using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>Lowers one checked function's statements to blocks of IR. Every value gets its own slot.</summary>
public sealed class FunctionLowering : IStatementVisitor
{
    private const string WhileHead = "while_head";
    private const string WhileGuard = "while_guard";
    private const string WhileExceeded = "while_exceeded";
    private const string WhileBody = "while_body";
    private const string WhileExit = "while_exit";

    private readonly IrBuilder _builder = new();
    private readonly Scopes<IrSlot> _scopes = new();
    private readonly ExpressionLowering _expressions;

    private FunctionLowering()
    {
        _expressions = new ExpressionLowering(_builder, _scopes);
    }

    public static IrFunction Lower(string symbol, FnDecl fn)
    {
        var lowering = new FunctionLowering();
        return lowering.LowerBody(symbol, fn.Body);
    }

    public void VisitLet(LetStatement let)
    {
        var slot = _builder.NewSlot();
        _builder.Emit(new IrCopy(slot, let.Value.Accept(_expressions)));
        _scopes.Bind(let.Name.Text, slot);
    }

    public void VisitWithMut(WithMutStatement write) =>
        _builder.Emit(new IrCopy(_expressions.VisitName(write.Target), write.Value.Accept(_expressions)));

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
        _builder.Seal(new IrBranch(loop.Condition.Accept(_expressions), guard, exit));

        _builder.Start(guard);
        var within = _builder.NewSlot();
        _builder.Emit(new IrLess(within, counter, _builder.Constant(IntegerLiterals.Read(loop.Bound))));
        _builder.Seal(new IrBranch(within, body, exceeded));

        _builder.Start(exceeded);
        _builder.Seal(new IrRaise(IrRaiseKind.IterationBoundExceeded));

        _builder.Start(body);
        _builder.Emit(new IrAdd(counter, counter, _builder.Constant(1)));
        _scopes.Push();
        LowerStatements(loop.Body);
        _scopes.Pop();
        _builder.Seal(new IrJump(head));

        _builder.Start(exit);
    }

    private IrFunction LowerBody(string symbol, Block body)
    {
        var tail = body.Tail ?? throw new InvalidOperationException("the checker let through a body without a value");
        _scopes.Push();
        LowerStatements(body);
        _builder.Seal(new IrReturn(tail.Accept(_expressions)));
        _scopes.Pop();
        return _builder.Finish(symbol);
    }

    private void LowerStatements(Block block)
    {
        foreach (var statement in block.Statements)
        {
            statement.Accept(this);
        }
    }
}
