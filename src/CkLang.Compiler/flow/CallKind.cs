namespace CkLang.Compiler.Flow;

/// <summary>
/// How a call lowers: its leaf's expression at the call, with each parameter read as its argument; its callee's body
/// at the call; or a call into a specialization of its callee, which every call site with the same binding shares.
/// </summary>
public enum CallKind
{
    Substitute,
    Inline,
    Wrap,
}
