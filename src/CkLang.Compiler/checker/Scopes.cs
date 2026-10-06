namespace CkLang.Compiler.Checker;

/// <summary>
/// Nested name scopes, innermost first on lookup. Only the checker resolves a name; it records each name's
/// declaration, and every later phase reads that record.
/// </summary>
public sealed class Scopes<T>
    where T : notnull
{
    private readonly Stack<Dictionary<string, T>> _stack = new();

    public void Push() => _stack.Push(new Dictionary<string, T>(StringComparer.Ordinal));

    public void Pop() => _stack.Pop();

    public void Bind(string name, T value) => _stack.Peek()[name] = value;

    public bool TryLookup(string name, out T value)
    {
        foreach (var scope in _stack)
        {
            if (scope.TryGetValue(name, out var found))
            {
                value = found;
                return true;
            }
        }

        value = default!;
        return false;
    }
}
