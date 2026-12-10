using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Proves the declaration of each Floor leaf of the kernel, where Floor.ckh writes it, so its calls are lowered by what
/// it proves and guess nothing: the number of its syscall fits one; its answer is `R or E`, a value in a word or Unit
/// and a record of one Int field, the kernel's error number; and the kernel can be passed each of its values: a value
/// in a word, a record, a list of bytes or of records, which the kernel counts by its slots, or a path, a list of bytes
/// of a type of the kernel `{ terminated: true }`. At most one value is passed for the kernel to write, a list or a
/// record the leaf takes mut.
/// </summary>
public static class KernelLeaves
{
    /// <summary>Proves <paramref name="fn"/>, a leaf of the kernel, and writes the leaf it is into its <see cref="HirFn.Kernel"/>.</summary>
    public static void Declare(HirFn fn, CheckedProgram program, ErrorSink sink)
    {
        var syscall = fn.Syscall!;
        if (!IntegerLiterals.TryRead(syscall, out var number) || number > int.MaxValue)
        {
            throw Refuse.At(sink, fn.Span, syscall, $"the leaf `{fn.Name.Text}` makes the syscall {syscall.Text}, past any syscall's number",
                "A leaf of the kernel writes the number Linux on x86-64 gives its syscall.", ErrorCodes.KernelAttribute);
        }

        var (result, error) = Answer(fn, program, sink);
        var passes = new List<KernelPassing>();
        HirValueParameter? written = null;
        foreach (var parameter in fn.Signature.Parameters.Parameters)
        {
            var pass = Passing(parameter, program, sink);
            var writes = pass is KernelPassing.Free or KernelPassing.Written;
            if (writes && written is not null)
            {
                throw Refuse.At(sink, parameter.Span, $"the leaf `{fn.Name.Text}` takes `{parameter.Name.Text}` mut after `{written.Name.Text}`, and the kernel writes one value of a call",
                    "Take one parameter mut, the list or the record the syscall writes.", ErrorCodes.KernelParameter);
            }

            if (writes)
            {
                written = parameter;
            }

            passes.Add(pass);
        }

        fn.Kernel.Write(program.Phase, new KernelLeaf((int)number, result, error, passes));
    }

    /// <summary>The two sides of the union <paramref name="fn"/> answers: its result, a value in a word or Unit, and its error, a record of one Int field.</summary>
    private static (CkType Result, RecordType Error) Answer(HirFn fn, CheckedProgram program, ErrorSink sink)
    {
        var answer = Refuse.Usable(program.Read(fn.Signature.Result));
        if (answer is not UnionType { Cases: [var first, var second] })
        {
            throw NoAnswer(fn, answer, sink);
        }

        if (Errno(first, program) is { } firstError && Word(second))
        {
            return (second, firstError);
        }

        if (Errno(second, program) is { } secondError && Word(first))
        {
            return (first, secondError);
        }

        throw NoAnswer(fn, answer, sink);
    }

    /// <summary><paramref name="side"/> when it is a record of one Int field, the kernel's error number; else null.</summary>
    private static RecordType? Errno(CkType side, CheckedProgram program)
    {
        if (program.Records.RecordOf(side) is not { Fields: [var number] } record)
        {
            return null;
        }

        if (number.Type != program.Items.Int)
        {
            return null;
        }

        return record.Type;
    }

    /// <summary>Whether <paramref name="side"/> is a result the kernel answers in its word: a value in a word, or Unit, which answers none.</summary>
    private static bool Word(CkType side) => side.Scalar || side is UnitType;

    private static ReportedRefusal NoAnswer(HirFn fn, CkType answer, ErrorSink sink) =>
        Refuse.At(sink, fn.Signature.Returns.Span, $"the leaf `{fn.Name.Text}` answers `{answer}`, not a result and the kernel's error number",
            "A leaf of the kernel answers `R or E`: R a value in a word or Unit, E a record of one Int field, as `Int or Errno`.", ErrorCodes.KernelAnswer);

    /// <summary>How the value of <paramref name="parameter"/> is passed to the kernel; a value it cannot be passed is refused.</summary>
    private static KernelPassing Passing(HirValueParameter parameter, CheckedProgram program, ErrorSink sink)
    {
        var type = Refuse.Usable(program.Read(parameter.Stored));
        var stored = DistinctType.Stored(type);
        var mut = parameter.IsMut;
        if (type is DistinctType { Declaration.Terminated: true })
        {
            if (stored is not ListType { HoldsText: true })
            {
                throw Unpassable(parameter, type, "a path whose representation is no list of bytes", sink);
            }

            if (mut)
            {
                throw Unpassable(parameter, type, "a path the kernel would write", sink);
            }

            return KernelPassing.Terminated;
        }

        if (stored is ListType list)
        {
            if (!list.HoldsText && DistinctType.Stored(list.Element) is not RecordType)
            {
                throw Unpassable(parameter, type, "a list of other than bytes or records", sink);
            }

            return mut ? KernelPassing.Free : KernelPassing.Filled;
        }

        if (stored is RecordType)
        {
            return mut ? KernelPassing.Written : KernelPassing.Place;
        }

        if (!stored.Scalar)
        {
            throw Unpassable(parameter, type, "no value in a word, record, list of bytes or path", sink);
        }

        if (mut)
        {
            throw Unpassable(parameter, type, "a value in a word the kernel would write", sink);
        }

        return KernelPassing.Word;
    }

    private static ReportedRefusal Unpassable(HirValueParameter parameter, CkType type, string what, ErrorSink sink) =>
        Refuse.At(sink, parameter.Span, $"`{parameter.Name.Text}` of a leaf of the kernel takes `{type}`, {what}",
            "A leaf of the kernel takes values in a word, records, lists of bytes or records and paths, and mut at most one list or record.", ErrorCodes.KernelParameter);
}
