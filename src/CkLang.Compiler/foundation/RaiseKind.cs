namespace CkLang.Compiler.Foundation;

/// <summary>The run-time errors a program raises, which every back end stage names alike.</summary>
public enum RaiseKind
{
    /// <summary>A `while&lt;N&gt;` loop was about to begin iteration N+1.</summary>
    IterationBoundExceeded,

    /// <summary>An integer operation or conversion left the range of its type.</summary>
    IntegerOverflow,

    /// <summary>A division or remainder by zero.</summary>
    DivideByZero,

    /// <summary>A shift by an amount below zero or at least the width of its type.</summary>
    ShiftPastWidth,

    /// <summary>`xs[i]` read an element outside the capacity.</summary>
    ReadOutsideBounds,

    /// <summary>`mut xs[i] with v` wrote an element outside the capacity, or an append wrote to a full list.</summary>
    WriteOutsideBounds,
}
