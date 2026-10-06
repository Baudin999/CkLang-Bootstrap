namespace CkLang.Compiler.Ir;

/// <summary>The run-time errors this slice raises.</summary>
public enum IrRaiseKind
{
    /// <summary>A `while&lt;N&gt;` loop was about to begin iteration N+1.</summary>
    IterationBoundExceeded,

    /// <summary>An integer operation left the range of its type.</summary>
    IntegerOverflow,
}
