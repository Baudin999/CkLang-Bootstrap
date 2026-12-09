namespace CkLang.CLI;

/// <summary>
/// Runs items at once, on one worker thread per CPU the process may use, each worker taking the next item no worker
/// took until none is left, the items a caller marks first before the rest, and answers each item's result in the order
/// given, as it completes. A worker opens on its own thread before it takes an item and closes what it holds once none is left; one
/// that does not open takes none, so the others run every item. What running an item throws is that item's result alone.
/// </summary>
internal sealed class Pool<TItem, TResult>
{
    /// <summary>
    /// The stack of each worker's thread: what the main thread gets on Linux, so a deep program compiles on a worker as
    /// it does alone.
    /// </summary>
    private const int Stack = 8 << 20;

    private readonly IReadOnlyList<TItem> _items;
    private readonly IReadOnlyList<TaskCompletionSource<TResult>> _results;

    /// <summary>The index of each item, in the order the workers take them.</summary>
    private readonly IReadOnlyList<int> _starts;
    private int _taken = -1;

    private Pool(IReadOnlyList<TItem> items, IReadOnlyList<int> starts)
    {
        _items = items;
        _starts = starts;
        _results = [.. items.Select(_ => new TaskCompletionSource<TResult>())];
    }

    /// <summary>
    /// Starts the workers over <paramref name="items"/>, each opened by <paramref name="open"/> on its own thread, given
    /// its number counted from 0, and answers each item's result, in the order given. The items
    /// <paramref name="first"/> marks are taken before the rest, so a long item never trails them; each part keeps the
    /// order given.
    /// </summary>
    public static IReadOnlyList<Task<TResult>> Started(IReadOnlyList<TItem> items, Func<TItem, bool> first,
        Func<int, PoolWorker<TItem, TResult>?> open)
    {
        var starts = new List<int>();
        for (var index = 0; index < items.Count; index++)
        {
            if (first(items[index]))
            {
                starts.Add(index);
            }
        }

        for (var index = 0; index < items.Count; index++)
        {
            if (!first(items[index]))
            {
                starts.Add(index);
            }
        }

        var pool = new Pool<TItem, TResult>(items, starts);
        var workers = Workers(items.Count);
        for (var number = 0; number < workers; number++)
        {
            var own = number;
            var thread = new Thread(() => pool.Work(open(own)), Stack) { IsBackground = true };
            thread.Start();
        }

        return [.. pool._results.Select(result => result.Task)];
    }

    /// <summary>How many workers run <paramref name="items"/> items: one per CPU the process may use, and no more than the items.</summary>
    public static int Workers(int items) => Math.Min(Environment.ProcessorCount, items);

    /// <summary>One worker: runs the next item no worker took until none is left, then closes what it holds.</summary>
    private void Work(PoolWorker<TItem, TResult>? worker)
    {
        if (worker is null)
        {
            return;
        }

        using var held = worker.Held;
        while (Take() is { } index)
        {
            var result = _results[index];
            try
            {
                result.SetResult(worker.Run(_items[index]));
            }
            catch (Exception thrown)
            {
                result.SetException(thrown);
            }
        }
    }

    /// <summary>The index of the next item no worker took, or null when none is left.</summary>
    private int? Take()
    {
        var index = Interlocked.Increment(ref _taken);
        if (index >= _items.Count)
        {
            return null;
        }

        return _starts[index];
    }
}
