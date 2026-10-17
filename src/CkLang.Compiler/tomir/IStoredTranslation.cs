using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>What the translation of a list or a record asks of the translation of the values stored around and inside it.</summary>
public interface IStoredTranslation
{
    /// <summary>Where the translation of the function stands.</summary>
    FunctionState State { get; }

    /// <summary><paramref name="value"/>, a value of <paramref name="type"/>, written at <paramref name="at"/>.</summary>
    void Store(HirExpression value, CkType type, MirLocation at);

    /// <summary>The value of <paramref name="type"/> at <paramref name="from"/> copied to <paramref name="to"/>.</summary>
    void Copy(MirLocation from, MirLocation to, CkType type, HirSpan at);

    /// <summary>The place of the scalar of <paramref name="type"/> at <paramref name="at"/>.</summary>
    MirPlace Scalar(HirSpan span, CkType type, MirLocation at);

    /// <summary>The scalar of <paramref name="type"/> at <paramref name="at"/>, read into a temporary.</summary>
    MirOperand Load(HirSpan span, CkType type, MirLocation at);

    /// <summary>Where the list or record <paramref name="place"/> names lies.</summary>
    MirLocation Place(HirExpression place);
}
