using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>What the translation of a list, a record or a data value asks of the translation of the values stored around and inside it.</summary>
public interface IStoredTranslation
{
    /// <summary>Where the translation of the function stands.</summary>
    Frame Frame { get; }

    /// <summary>The value at <paramref name="from"/> copied to <paramref name="to"/>.</summary>
    void Copy(MirPlace from, MirPlace to);

    /// <summary>The scalar of <paramref name="type"/> at <paramref name="at"/> written with <paramref name="operand"/>.</summary>
    void Put(CkType type, MirPlace at, MirOperand operand);

    /// <summary>The load of the scalar of <paramref name="type"/> at <paramref name="at"/>.</summary>
    MirLoad Loaded(CkType type, MirPlace at);

    /// <summary>The value of <paramref name="type"/> at <paramref name="from"/> written at <paramref name="to"/>.</summary>
    void Moved(CkType type, MirPlace from, MirPlace to);

    /// <summary>
    /// The value of <paramref name="from"/> at <paramref name="source"/> written at <paramref name="target"/> as a value of
    /// <paramref name="into"/>, which the coercion at <paramref name="coercion"/> converts it into.
    /// </summary>
    void Widened(CkType from, CkType into, MirPlace source, MirPlace target, HirSpan coercion);

    /// <summary>Where the value stored in bytes that <paramref name="place"/> answers lies.</summary>
    MirPlace Place(HirExpression place);

    /// <summary>Where the value of <paramref name="value"/>, a value of <paramref name="type"/> stored in bytes, lies.</summary>
    MirPlace Located(HirExpression value, CkType type);

    /// <summary><paramref name="value"/> written as the value of <paramref name="type"/> at <paramref name="at"/>, which lies in the local <paramref name="root"/>.</summary>
    void Written(HirExpression value, CkType type, MirPlace at, HirNode root);

    /// <summary>The value of <paramref name="value"/>, a value of <paramref name="type"/> stored in bytes, written into a temporary of its own.</summary>
    MirPlace Copied(HirExpression value, CkType type);

    /// <summary>
    /// Where the value of <paramref name="value"/>, stored in bytes, holds what it is here until it is copied, which a
    /// later write <paramref name="written"/> may change.
    /// </summary>
    MirPlace Kept(HirExpression value, CkType type, bool written);

    /// <summary>The translation of a record, which answers where a field lies.</summary>
    RecordTranslation Records { get; }

    /// <summary>The translation of a data value, which answers where a variant's fields lie and tests its tag.</summary>
    DataTranslation Data { get; }
}
