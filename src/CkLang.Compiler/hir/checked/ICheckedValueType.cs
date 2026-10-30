using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A record or a data type whose fields all resolved: a <see cref="CheckedRecord"/> or a <see cref="CheckedData"/>,
/// made from its declaration once per instantiation.
/// </summary>
public interface ICheckedValueType
{
    public CkType Type { get; }
}
