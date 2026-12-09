namespace CkLang.CLI;

/// <summary>One item a verb that runs many ran: what it came to, and its time.</summary>
public sealed record Timed<TResult>(TResult Result, TimedItem Time);
