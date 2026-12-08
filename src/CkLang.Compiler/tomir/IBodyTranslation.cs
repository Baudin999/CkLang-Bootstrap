using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>What the translation of a loop, a branch, a call, a conversion or a list asks of the translation of the body around it.</summary>
public interface IBodyTranslation
{
    /// <summary>The operand that holds the value of <paramref name="expression"/>, once its work is emitted.</summary>
    MirOperand Translate(HirExpression expression);

    /// <summary>
    /// The operands <paramref name="take"/> makes of <paramref name="expressions"/> in source order, each by its index and
    /// told whether an expression after it may write; each holds the value it had where the source reads it.
    /// </summary>
    IReadOnlyList<MirOperand> InOrder(IReadOnlyList<HirExpression> expressions, Func<int, bool, MirOperand> take);

    /// <summary>Runs <paramref name="unit"/>, an expression of type Unit, for what it does; it makes no operand and stores no byte.</summary>
    void Perform(HirExpression? unit);

    /// <summary>
    /// The operand <paramref name="take"/> makes, told whether any of <paramref name="later"/> may write; it holds the
    /// value it had where the source reads it.
    /// </summary>
    MirOperand Before(IEnumerable<HirExpression> later, Func<bool, MirOperand> take);

    /// <summary>
    /// Ends the open block with a jump on the Bool <paramref name="condition"/>, once its work is emitted: to
    /// <paramref name="holds"/> when it holds, else to <paramref name="fails"/>.
    /// </summary>
    void Branch(HirExpression condition, MirBlockId holds, MirBlockId fails);

    /// <summary>
    /// The value of <paramref name="from"/> at <paramref name="source"/> written at <paramref name="target"/> as a value
    /// of <paramref name="into"/> by the `widen` <paramref name="widener"/> names, which the conversion at
    /// <paramref name="at"/> calls.
    /// </summary>
    void Widened(Widener widener, CkType from, CkType into, MirPlace source, MirPlace target, HirSpan at);

    /// <summary><paramref name="expression"/> as a value of <paramref name="type"/>, checked to fit it when it narrows.</summary>
    MirOperand Converted(HirExpression expression, CkType type);

    /// <summary>The work of <paramref name="expression"/>, whose value nothing reads.</summary>
    void Evaluate(HirExpression expression);

    void Statements(IEnumerable<HirStatement> statements);

    /// <summary>
    /// <paramref name="value"/>, a value of <paramref name="type"/>, written at <paramref name="at"/>; null is the value a
    /// block that ends without one answers, Unit's.
    /// </summary>
    void Store(HirExpression? value, CkType type, MirPlace at);
}
