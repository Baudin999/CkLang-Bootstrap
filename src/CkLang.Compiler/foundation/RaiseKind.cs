namespace CkLang.Compiler.Foundation;

/// <summary>The run-time errors a program raises, which every back end stage names alike.</summary>
public enum RaiseKind
{
    /// <summary>A `while&lt;N&gt;` loop was about to begin iteration N+1.</summary>
    IterationBoundExceeded,

    /// <summary>A function of `rec&lt;N&gt;` was about to begin level N+1 of its recursion.</summary>
    RecursionBoundExceeded,

    /// <summary>An integer operation or conversion left the range of its type.</summary>
    IntegerOverflow,

    /// <summary>A float rounded to an integer its type does not hold, or a NaN or an infinity, which round to no integer.</summary>
    RoundedPastType,

    /// <summary>A division or remainder by zero.</summary>
    DivideByZero,

    /// <summary>A shift by an amount below zero or at least the width of its type.</summary>
    ShiftPastWidth,

    /// <summary>`xs[i]` read an element outside the capacity.</summary>
    ReadOutsideBounds,

    /// <summary>`mut xs[i] with v` wrote an element outside the capacity, or an append wrote to a full list.</summary>
    WriteOutsideBounds,

    /// <summary>The value of a slot was read where the slot is empty, as `mut rows[0] with rows[0].clear()` reads rows[0].</summary>
    ReadEmptySlot,

    /// <summary>
    /// `Assert::that(condition)` held a condition that failed. It logs and crashes the program on purpose, and nothing
    /// ever traps it: the programmer said the condition must hold, and it did not.
    /// </summary>
    AssertFailed,
}
