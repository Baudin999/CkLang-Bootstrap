using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>The leaf the checker resolved for each operator application. Lowering reads these and never resolves again.</summary>
public sealed class OperatorLeaves
{
    private readonly Dictionary<BinaryExpression, ResolvedOperator> _resolved = new(ReferenceEqualityComparer.Instance);

    public ResolvedOperator Note(BinaryExpression binary, ResolvedOperator resolved)
    {
        _resolved[binary] = resolved;
        return resolved;
    }

    public ResolvedOperator Of(BinaryExpression binary) =>
        _resolved.TryGetValue(binary, out var resolved)
            ? resolved
            : throw new InvalidOperationException($"the checker resolved no operator for `{binary}`");
}
