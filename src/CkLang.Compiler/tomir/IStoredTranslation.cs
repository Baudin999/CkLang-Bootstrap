using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>What the translation of a list, a record or a data value asks of the translation of the values stored around and inside it.</summary>
public interface IStoredTranslation
{
    /// <summary>Where the translation of the function stands.</summary>
    Frame Frame { get; }

    /// <summary>The value of <paramref name="type"/> at <paramref name="from"/> copied to <paramref name="to"/>.</summary>
    void Copy(MirLocation from, MirLocation to, CkType type);

    /// <summary>The scalar of <paramref name="type"/> at <paramref name="at"/> written with <paramref name="operand"/>.</summary>
    void Put(HirSpan span, CkType type, MirLocation at, MirOperand operand);

    /// <summary>The load of the scalar of <paramref name="type"/> at <paramref name="at"/>.</summary>
    MirLoad Loaded(HirSpan span, CkType type, MirLocation at);

    /// <summary>Where the value stored in bytes that <paramref name="place"/> answers lies.</summary>
    MirLocation Place(HirExpression place);

    /// <summary>Where the value of <paramref name="value"/>, a value of <paramref name="type"/> stored in bytes, lies.</summary>
    MirLocation Located(HirExpression value, CkType type);

    /// <summary>The locals a write of <paramref name="place"/> writes.</summary>
    IReadOnlySet<HirNode> Roots(HirExpression place);

    /// <summary>Whether <paramref name="value"/> reads any of <paramref name="roots"/>.</summary>
    bool Reads(HirExpression value, IReadOnlySet<HirNode> roots);

    /// <summary><paramref name="value"/> written as the value of <paramref name="type"/> at <paramref name="at"/>, which lies in the locals <paramref name="roots"/>.</summary>
    void Written(HirExpression value, CkType type, MirLocation at, IReadOnlySet<HirNode> roots);

    /// <summary>The value of <paramref name="value"/>, a value of <paramref name="type"/> stored in bytes, written into a temporary of its own.</summary>
    MirLocation Copied(HirExpression value, CkType type);

    /// <summary>The translation of a record, which answers where a field lies.</summary>
    RecordTranslation Records { get; }

    /// <summary>The translation of a data value, which answers where a variant's fields lie and tests its tag.</summary>
    DataTranslation Data { get; }
}
