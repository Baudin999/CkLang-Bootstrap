using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// `xs with mut xs ++ [a, b];` appends a and b to xs in place: the one spelling of an append. Each element is of the
/// list's element type, and an append past the capacity raises at run time. `++` is the operator whose trait is the
/// stdlib's `Concat`; no impl of it is delivered, so this statement is the one place it is read.
/// </summary>
public sealed class AppendStatements(CheckedProgram program, OperatorTable operators, ExpectedTypes expected, Func<Expression, CkType> type)
{
    private const string ConcatTrait = "Concat";

    /// <summary>Whether <paramref name="write"/> into a place of <paramref name="target"/> is an append, which it checks and notes.</summary>
    public bool Check(WithMutStatement write, CkType target)
    {
        if (target is not ListType list || write.Value is not BinaryExpression { Right: ListExpression added } concat
            || operators.Declaration(concat.Operator.Text).Trait?.Text != ConcatTrait)
        {
            return false;
        }

        type(concat.Left);
        if (!Places.Same(program.Names, concat.Left, write.Target))
        {
            throw new DiagnosticException(concat.Left.File, concat.Left.Span,
                $"an append extends the list it writes, so `{concat.Left.File.Slice(concat.Left.Span)}` must be `{write.Target.File.Slice(write.Target.Span)}`",
                "Write the append as `xs with mut xs ++ [v];`.");
        }

        foreach (var element in added.Elements)
        {
            expected.Expect(element.Value, list.Element);
        }

        program.Appends.Note(write, added);
        return true;
    }
}
