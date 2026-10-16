using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>What the translation of a loop, a branch, a call or a conversion asks of the translation of the body around it.</summary>
public interface IBodyTranslation
{
    /// <summary>The operand that holds the value of <paramref name="expression"/>, once its work is emitted.</summary>
    MirOperand Translate(HirExpression expression);

    /// <summary>The work of <paramref name="expression"/>, whose value nothing reads: a name does none.</summary>
    void Evaluate(HirExpression expression);

    void Statements(IEnumerable<HirStatement> statements);
}
