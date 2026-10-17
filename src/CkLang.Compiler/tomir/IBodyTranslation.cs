using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>What the translation of a loop, a branch, a call, a conversion or a list asks of the translation of the body around it.</summary>
public interface IBodyTranslation
{
    /// <summary>The operand that holds the value of <paramref name="expression"/>, once its work is emitted.</summary>
    MirOperand Translate(HirExpression expression);

    void Statements(IEnumerable<HirStatement> statements);
}
