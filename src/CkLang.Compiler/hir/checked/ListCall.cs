using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A call that is one of the Floor leaves of every list, on <paramref name="List"/>: its slots, known at compile time;
/// its first empty slot; the list with its slots emptied, all or one; the list side by side with
/// <paramref name="Items"/>, a new list of both capacities; the filled items of <paramref name="Items"/> written into its
/// free slots where it lies; or its bytes before its first empty slot written to stdout, when it is a list of bytes.
/// `Floor::slots&lt;T, n&gt;(c)` is the leaf itself, and `xs.len()` reaches it in place, through the method the
/// stdlib's impl of `Collection` gives every list. A clear empties every slot, or the one slot <paramref name="Slot"/>
/// when it has one, as `xs.clear(i)` does; reached in place, it is the value of the write `mut xs with xs.clear();`,
/// which empties xs where it lies. An append is the one leaf that writes its list: `xs.append(ys)` writes xs where it
/// lies and answers `Unit or CollectionFull`, and <paramref name="Root"/> is the name it writes, which the checker
/// resolved as it resolves a write's.
/// </summary>
public sealed record ListCall(ListMethod Method, HirExpression List, HirExpression? Slot = null, HirExpression? Items = null, HirName? Root = null)
{
    /// <summary>
    /// The call of <paramref name="method"/> over <paramref name="arguments"/>, the list first: a clear's second argument
    /// is its slot, and a concatenation's or an append's the other list.
    /// </summary>
    public static ListCall Of(ListMethod method, IReadOnlyList<HirExpression> arguments)
    {
        var second = arguments.ElementAtOrDefault(1);
        if (method is ListMethod.Concat or ListMethod.Append)
        {
            return new ListCall(method, arguments[0], Items: second);
        }

        return new ListCall(method, arguments[0], Slot: second);
    }

    /// <summary>Whether the call writes <see cref="List"/> where it lies, as an append does, rather than answer a value of it.</summary>
    public bool WritesList => Writes(Method);

    /// <summary>Whether a call of <paramref name="method"/>, null for no leaf of every list, writes its list where it lies.</summary>
    public static bool Writes(ListMethod? method) => method is ListMethod.Append;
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
}
