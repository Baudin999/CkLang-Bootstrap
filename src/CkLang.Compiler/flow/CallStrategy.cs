namespace CkLang.Compiler.Flow;

/// <summary>How a call lowers: its callee's body in the caller, or a call into one specialization of the callee.</summary>
public enum CallStrategy
{
    /// <summary>The callee's body lowers at the call, its parameters and locals slots of the caller's region.</summary>
    Inline,

    /// <summary>The call enters a specialization of the callee, which has its own region and its parameters in it.</summary>
    Wrap,
}
