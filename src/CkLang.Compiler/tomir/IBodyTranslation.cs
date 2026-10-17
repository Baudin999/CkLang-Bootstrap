using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>What the translation of a loop, a branch, a call, a conversion or a list asks of the translation of the body around it.</summary>
public interface IBodyTranslation
{
    /// <summary>The operand that holds the value of <paramref name="expression"/>, once its work is emitted.</summary>
    MirOperand Translate(HirExpression expression);

    /// <summary>The work of <paramref name="expression"/>, whose value nothing reads: a name does none.</summary>
    void Evaluate(HirExpression expression);

    /// <summary><paramref name="expression"/> as a value of <paramref name="type"/>, as <see cref="Conversions"/> converts it.</summary>
    MirOperand Converted(HirExpression expression, CkType type);

    /// <summary>The local <paramref name="place"/> names, which a write or an index reaches in place; any other place does not lower yet.</summary>
    MirLocal Place(HirExpression place);

    void Statements(IEnumerable<HirStatement> statements);
}
