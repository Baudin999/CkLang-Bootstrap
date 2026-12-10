using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A call that is one of the Floor leaves of every list, on <paramref name="List"/>: its slots, known at compile time;
/// its first empty slot; its slots emptied where it lies, all or one; the list side by side with
/// <paramref name="Items"/>, a new list of both capacities; the filled items of <paramref name="Items"/> written into its
/// free slots where it lies; or its bytes before its first empty slot written to stdout, when it is a list of bytes. A
/// leaf of files takes the path as its list: a read writes the file's bytes into <paramref name="Items"/>, a write or an
/// append writes those of <paramref name="Items"/> into the file, a directory's entries writes its names into
/// <paramref name="Items"/>, and a size, a remove or a make takes the path alone.
/// `Floor::slots(c)` is the leaf itself, and `xs.len()` reaches it in place, through the method the
/// stdlib's impl of `Collection` gives every list. A clear empties every slot, or the one slot <paramref name="Slot"/>
/// when it has one, as `xs.clear(i)` does. A clear and an append take their list as a mut parameter, so the call lends
/// the list, which the leaf writes where it lies.
/// </summary>
public sealed record ListCall(ListMethod Method, HirExpression List, HirExpression? Slot = null, HirExpression? Items = null)
{
    /// <summary>
    /// The call of <paramref name="method"/> over <paramref name="arguments"/>, the list first: a clear's second argument
    /// is its slot, and a concatenation's or an append's the other list.
    /// </summary>
    public static ListCall Of(ListMethod method, IReadOnlyList<HirExpression> arguments)
    {
        var second = arguments.ElementAtOrDefault(1);
        if (method is ListMethod.Concat or ListMethod.Append or ListMethod.ReadFile or ListMethod.WriteFile or ListMethod.AppendFile or ListMethod.DirectoryEntries)
        {
            return new ListCall(method, arguments[0], Items: second);
        }

        return new ListCall(method, arguments[0], Slot: second);
    }
}

/// <summary>The Floor leaves of every list.</summary>
public enum ListMethod
{
    Len,
    Pos,
    Clear,
    Concat,
    Append,
    Stdout,
    ReadFile,
    WriteFile,
    AppendFile,
    FileSize,
    RemoveFile,
    DirectoryEntries,
    MakeDirectory,
    RemoveDirectory,
}
