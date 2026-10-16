using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>A value translated into the type its place wants.</summary>
public sealed class Conversions(FunctionState state)
{
    /// <summary>
    /// <paramref name="expression"/> as a value of <paramref name="type"/>. Only an integer narrowing does work: a value
    /// the checker knows it already fitted, and any other is checked to fit.
    /// </summary>
    public MirOperand Converted(HirExpression expression, CkType type)
    {
        var value = state.Body.Translate(expression);
        if (state.Program.TypeOf(expression) is IntegerType wide && type is IntegerType narrow && !narrow.HoldsAll(wide)
            && expression.Accept(state.Program.Known) is null)
        {
            state.CheckFits(value, narrow);
        }

        return value;
    }
}
