using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The type the checker settled for each expression it read. A string or list literal has the type of the slot it was
/// written into, which is where its bound comes from. Lowering reads these and never types an expression again.
/// </summary>
public sealed class ExpressionTypes
{
    private readonly Dictionary<Expression, CkType> _types = new(ReferenceEqualityComparer.Instance);

    /// <summary>Records the type of an expression and answers it.</summary>
    public CkType Note(Expression expression, CkType type)
    {
        _types[expression] = type;
        return type;
    }

    public CkType Of(Expression expression) =>
        _types.TryGetValue(expression, out var type)
            ? type
            : throw new InvalidOperationException($"the checker settled no type for `{expression}`");
}
