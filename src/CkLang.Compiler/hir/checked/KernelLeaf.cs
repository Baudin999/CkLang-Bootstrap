using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>How a leaf of the kernel passes the value of one of its parameters to the kernel.</summary>
public enum KernelPassing
{
    /// <summary>A value in a word, as it is.</summary>
    Word,

    /// <summary>A record, by the address where it lies, which the kernel reads.</summary>
    Place,

    /// <summary>A record the leaf takes mut, by the address where it lies, which the kernel writes.</summary>
    Written,

    /// <summary>A list of bytes or of records, by the address of its first slot and the count of its filled slots, which the kernel reads.</summary>
    Filled,

    /// <summary>A list of bytes or of records the leaf takes mut, by the address of its first empty slot and the count of its free slots, which the kernel writes.</summary>
    Free,

    /// <summary>A path, a list of bytes of a distinct type of the kernel, by the address of its bytes ended by a 0 byte.</summary>
    Terminated,
}

/// <summary>
/// A Floor leaf of the kernel as the checker proved it: the number of the syscall it makes, <paramref name="Number"/>;
/// the two sides of the union it answers, <paramref name="Result"/>, a value in a word or Unit, and
/// <paramref name="Error"/>, a record of one Int field, the kernel's error number; and how each of its parameters is
/// passed, <paramref name="Passes"/>, in order. At most one of them is passed for the kernel to write.
/// </summary>
public sealed record KernelLeaf(int Number, CkType Result, RecordType Error, IReadOnlyList<KernelPassing> Passes)
{
    /// <summary>Whether the kernel writes a value the leaf passes, a list's free slots or a record it takes mut.</summary>
    public bool WritesMemory => Passes.Any(pass => pass is KernelPassing.Free or KernelPassing.Written);
}
