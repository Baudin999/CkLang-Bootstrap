using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Types `Floor::leaf&lt;T&gt;(a, b)`, the last word of a stdlib method's body: the call of a leaf the compiler lowers
/// to one machine operation. The leaf works at its first type argument, which each argument is, but a shift's amount,
/// which is its second. A comparison answers the Bool, any other leaf the type it works at. The call reaches no
/// function: it is the leaf, in place.
/// </summary>
public sealed class FloorCalls(Func<HirType, CkType> written, Action<HirExpression, CkType> expect, CkType truth, ErrorSink sink)
{
    /// <summary>The leaf segment of <paramref name="call"/>, a call of `Floor::leaf&lt;T&gt;(…)`, or null for any other call.</summary>
    public static HirPathSegment? Reaches(HirCall call) =>
        call.Callee is HirPath { Segments: [{ Name: var floor, Arguments: null }, { Arguments: not null } leaf] } && floor.Is(Syntax.FloorModule) ? leaf : null;

    /// <summary>Checks the arguments of <paramref name="call"/>, which reaches <paramref name="leaf"/>, and answers the leaf it is.</summary>
    public ResolvedOperator Check(HirCall call, HirPathSegment leaf)
    {
        var floor = FloorLeaves.Named(leaf.Name.Text);
        var types = leaf.Arguments!.Select(argument => written((HirType)argument)).ToList();
        var shifts = FloorOperations.Shifts(floor.Operation);
        if (call.Arguments.Count != floor.Arity || types.Count != (shifts ? 2 : 1))
        {
            throw Refuse.At(sink, call.Span, $"`Floor::{floor.Name}` takes {floor.Arity} values and {(shifts ? 2 : 1)} type arguments, and the call gives {call.Arguments.Count} and {types.Count}",
                "Call a Floor leaf as Floor.ckh declares it, as in `Floor::iadd<i64>(a, b)`.");
        }

        foreach (var (argument, index) in call.Arguments.Select((argument, index) => (argument, index)))
        {
            expect(argument, shifts && index == 1 ? types[1] : types[0]);
        }

        return new ResolvedOperator(floor, types[0], FloorOperations.Compares(floor.Operation) ? truth : types[0], call.Arguments);
    }
}
