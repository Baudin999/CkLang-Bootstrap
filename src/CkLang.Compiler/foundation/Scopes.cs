namespace CkLang.Compiler.Foundation;

/// <summary>Nested name scopes, innermost first on lookup. The checker keeps bindings in it; lowering keeps slots.</summary>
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
