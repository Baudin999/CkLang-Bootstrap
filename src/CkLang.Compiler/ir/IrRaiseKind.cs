namespace CkLang.Compiler.Ir;

/// <summary>The run-time errors this slice raises.</summary>
public enum IrRaiseKind
{
    /// <summary>A `while&lt;N&gt;` loop was about to begin iteration N+1.</summary>
    IterationBoundExceeded,

    /// <summary>An integer operation or conversion left the range of its type.</summary>
    IntegerOverflow,

    /// <summary>`xs[i]` read an element at or past the live length.</summary>
    ReadPastLength,

    /// <summary>`xs[i] with mut v` wrote past the live length, or appended to a full list.</summary>
    WritePastLength,
}
