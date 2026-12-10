using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Types `Floor::leaf(a, b)`, the last word of a stdlib method's body: the call of a leaf the compiler lowers to one
/// machine operation, a leaf of every list, `Floor::slots(c)`, which works on the list where it lies, or a leaf of the
/// kernel, `Floor::leaf(d, into, count)`, which makes the syscall its declaration numbers. Floor.ckh
/// declares the leaf: its parameters, whose types bind its type parameters, each with the floor types its guard lists,
/// and its result. Its values are fitted to its parameters as any call's are, so the values passed pin its type
/// parameters, and a list a mut parameter takes is lent as any call lends it. The call reaches no function: it is the
/// leaf, in place.
/// </summary>
public sealed class FloorCalls(CheckedProgram program, Calls calls)
{
    /// <summary>The leaf segment of <paramref name="call"/>, a call of `Floor::leaf(…)`, or null for any other call.</summary>
    public static HirPathSegment? Reaches(HirCall call) =>
        call.Callee is HirPath { Segments: [{ Name: var floor, Arguments: null }, var leaf] } && floor.Is(Syntax.FloorModule) ? leaf : null;

    /// <summary>
    /// Checks <paramref name="call"/>, which reaches <paramref name="leaf"/>, against Floor.ckh's declaration of it,
    /// and answers the leaf it is, at the type of its first value.
    /// </summary>
    public ResolvedOperator Check(HirCall call, HirPathSegment leaf)
    {
        var floor = FloorLeaves.Named(leaf.Name.Text);
        var (declared, types) = Fitted(call, leaf);
        var at = Substitution.Of(Stored(declared.Signature.Parameters.Parameters[0]), declared, types);
        return new ResolvedOperator(floor, at, Result(declared, types), call.Arguments);
    }

    /// <summary>
    /// Checks <paramref name="call"/>, which reaches <paramref name="leaf"/>, the leaf <paramref name="method"/> of every
    /// list, against Floor.ckh's declaration of it, and answers the call of it on the list it is given, and its result.
    /// </summary>
    public (ListCall Listed, CkType Result) Check(HirCall call, HirPathSegment leaf, ListMethod method)
    {
        var (declared, types) = Fitted(call, leaf);
        return (ListCall.Of(method, call.Arguments), Result(declared, types));
    }

    /// <summary>
    /// The literal of the syscall <paramref name="leaf"/> makes, which its declaration in Floor.ckh writes, or null when
    /// it is no leaf of the kernel.
    /// </summary>
    public static Token? Syscall(HirPathSegment leaf) => (leaf.Symbol.Value as FunctionSymbol)?.Function.Syscall;

    /// <summary>
    /// Checks <paramref name="call"/>, which reaches <paramref name="leaf"/>, a leaf of the kernel, against Floor.ckh's
    /// declaration of it, and answers the call of it on the values it is given, passed as the leaf's proven declaration
    /// says, and its result. A leaf whose declaration was refused stops the call with that refusal.
    /// </summary>
    public (KernelCall Kernel, CkType Result) Kernel(HirCall call, HirPathSegment leaf)
    {
        var (declared, types) = Fitted(call, leaf);
        var kernel = program.Read(declared.Kernel) ?? throw new ReportedRefusal();
        return (new KernelCall(kernel, call.Arguments), Result(declared, types));
    }

    /// <summary>
    /// The declaration of <paramref name="leaf"/>, and the types its type parameters take at <paramref name="call"/>,
    /// whose values are fitted to its parameters as any call's are.
    /// </summary>
    private (HirFn Declared, IReadOnlyList<CkType> Types) Fitted(HirCall call, HirPathSegment leaf)
    {
        var declared = (Refuse.Resolved(leaf.Symbol.Value) as FunctionSymbol)?.Function ?? throw new ReportedRefusal();
        var types = calls.FitArguments(call, new ResolvedCall(declared, null, call.Arguments, 0));
        return (declared, types);
    }

    /// <summary>The result of <paramref name="declared"/> at <paramref name="types"/>.</summary>
    private CkType Result(HirFn declared, IReadOnlyList<CkType> types) =>
        Substitution.Of(Refuse.Usable(program.Read(declared.Signature.Result)), declared, types);

    /// <summary>The type <paramref name="parameter"/> holds its value at.</summary>
    private CkType Stored(HirValueParameter parameter) => Refuse.Usable(program.Read(parameter.Stored));
}
