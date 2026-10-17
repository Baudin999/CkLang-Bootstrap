using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>What the translation of a list, a record or a data value asks of the translation of the values stored around and inside it.</summary>
public interface IStoredTranslation
{
    /// <summary>Where the translation of the function stands.</summary>
    FunctionState State { get; }

    /// <summary>The value of <paramref name="type"/> at <paramref name="from"/> copied to <paramref name="to"/>.</summary>
    void Copy(MirLocation from, MirLocation to, CkType type, HirSpan at);

    /// <summary>The place of the scalar of <paramref name="type"/> at <paramref name="at"/>.</summary>
    MirPlace Scalar(HirSpan span, CkType type, MirLocation at);

    /// <summary>The scalar of <paramref name="type"/> at <paramref name="at"/>, read into a temporary.</summary>
    MirOperand Load(HirSpan span, CkType type, MirLocation at);

    /// <summary>Where the value stored in bytes that <paramref name="place"/> answers lies.</summary>
    MirLocation Place(HirExpression place);

    /// <summary>Where the fields of <paramref name="variant"/> lie in the data value at <paramref name="data"/>.</summary>
    MirLocation Variant(MirLocation data, RecordType variant);

    /// <summary>Where the field <paramref name="name"/> of the record of <paramref name="type"/> at <paramref name="record"/> lies, and its type.</summary>
    (MirLocation At, CkType Type) Field(MirLocation record, RecordType type, string name);
}
