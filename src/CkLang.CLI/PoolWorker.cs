namespace CkLang.CLI;

/// <summary>One worker of a <see cref="Pool{TItem, TResult}"/>: how it runs an item, and what it holds until it closes, if anything.</summary>
internal sealed record PoolWorker<TItem, TResult>(Func<TItem, TResult> Run, IDisposable? Held);
