using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Resolves an operator application the way Operators.ck spells it: `a + b` is `trait.add(a, b)`, the trait's impl
/// is the one whose method takes the operand types, and that impl's body names one Floor leaf.
/// </summary>
public sealed class OperatorResolver(TraitRoster roster, OperatorTable operators, TypeResolver resolver)
{
    private const string ArgumentSeparator = ", ";

    private const string LeafOnlyHelp =
        "This compiler resolves an impl whose body is one Floor leaf over its parameters, as in `= Floor::iadd<i64>(a, b)`.";

    public ResolvedOperator Resolve(BinaryExpression binary, CkType left, CkType right)
    {
        var glyph = binary.Operator.Text;
        var declaration = operators.Declaration(glyph);
        if (declaration.Trait is not { } trait || declaration.Method is not { } method)
        {
            throw new DiagnosticException(binary.File, binary.Operator.Span,
                $"`{glyph}` has no trait in Operators.ck; its body is written out, and this compiler does not lower that body yet",
                "Write the condition with an operator that goes through a trait.");
        }

        var found = roster.Methods(trait.Text, method.Text, [left, right]);
        if (found.Count == 0)
        {
            throw new DiagnosticException(binary.File, binary.Operator.Span,
                $"`{glyph}` goes through `{trait.Text}`, and no impl of `{trait.Text}` takes {left} and {right}",
                "Write operands of one type that the stdlib implements the trait for, converting one with `::` if needed.");
        }

        if (found.Count > 1)
        {
            var second = found[1].Impl;
            throw new DiagnosticException(second.File, second.Trait.Name.Span,
                $"`{trait.Text}` is already implemented for {left} and {right}", "Keep one impl per operand pair.",
                code: ErrorCodes.DuplicateImpl);
        }

        return Leaf(binary, found[0].Impl, found[0].Method, left);
    }

    private ResolvedOperator Leaf(BinaryExpression binary, ImplDecl impl, FnDecl implMethod, CkType left)
    {
        var method = implMethod.Signature;
        if (FloorCall(implMethod) is not ({ } leaf, { } leafType) || !roster.IsLeaf(leaf.Text))
        {
            var arguments = string.Join(ArgumentSeparator,
                impl.Trait.Arguments?.Arguments.Select(argument => argument.File.Slice(argument.Type?.Span ?? argument.Size!.Span)) ?? []);
            throw new DiagnosticException(binary.File, binary.Operator.Span,
                $"`{binary.Operator.Text}` resolves to `{impl.Trait.Name.Text}<{arguments}>::{method.Name.Text}`, whose body is not one Floor leaf",
                LeafOnlyHelp);
        }

        var result = resolver.Resolve(method.Returns);
        return new ResolvedOperator(FloorLeaves.Named(leaf.Text), resolver.Resolve(leafType), result == left ? left : result);
    }

    /// <summary>
    /// The leaf and its one type argument when the body is `Floor::leaf&lt;T&gt;(a, b)` over the method's own
    /// parameters in order; else null.
    /// </summary>
    private static (Token Leaf, TypeRef Type)? FloorCall(FnDecl method) =>
        method.Body?.Value is CallExpression
        {
            Callee: PathExpression
            {
                Segments: [{ Name: var floor, Arguments: null }, { Name: var leaf, Arguments.Arguments: [{ Type: { } leafType }] }],
            },
        } call
        && floor.Is(Syntax.FloorModule)
        && call.Arguments.Select(argument => (argument.Value as NameExpression)?.Name.Text)
            .SequenceEqual(method.Signature.Parameters.Parameters.Select(parameter => parameter.Name.Text))
            ? (leaf, leafType)
            : null;
}
