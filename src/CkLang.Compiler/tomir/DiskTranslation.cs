using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The Floor leaves of files and directories, each over the whole file or directory its path names, each answering a union it writes where its call's
/// value goes. A leaf opens what it works on, if it opens it, and closes it again before it answers, so no descriptor
/// outlives it. The path is the bytes of its list before its first empty slot, copied into a list one slot longer whose
/// slots start zeroed, so the kernel reads it to a 0 byte that lies inside the copy. A failure of the kernel that means
/// nothing is at the path answers the stdlib's `NotFound`, one that means the kernel refuses the program answers
/// `NoAccess`, and any other crashes the program: the machine failed under it.
/// </summary>
public sealed class DiskTranslation(IStoredTranslation stored, ListTranslation lists)
{
    /// <summary>The error of a file that holds more bytes than the list it is read into has slots.</summary>
    private const string TooLargeName = "FileTooLarge";

    /// <summary>The error of a path at which something lies already.</summary>
    private const string ExistsName = "Exists";

    /// <summary>The error of a directory that holds entries.</summary>
    private const string NotEmptyName = "NotEmpty";

    /// <summary>The slot a read marks filled, counted up to the bytes it read.</summary>
    private const string ReadAt = "read.at";

    private readonly Counting _counting = new(stored.Frame);

    private readonly DirectoryEntries _entries = new(stored, lists);

    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;
    private MirFunctionBuilder Builder => stored.Frame.Builder;

    /// <summary>Whether <paramref name="method"/> is a leaf of files or directories.</summary>
    public static bool Works(ListMethod method) =>
        method is ListMethod.ReadFile or ListMethod.WriteFile or ListMethod.AppendFile or ListMethod.FileSize or ListMethod.RemoveFile
            or ListMethod.DirectoryEntries or ListMethod.MakeDirectory or ListMethod.RemoveDirectory;

    /// <summary><paramref name="call"/>, a call of a leaf of files, run, and the union it answers written at <paramref name="at"/>.</summary>
    public void Into(HirCall call, MirPlace at)
    {
        var leaf = State.Listed(call)!;
        var answer = new KernelAnswer(stored, call, (UnionType)State.TypeOf(call), at);
        var path = Path(lists.List(leaf.List), call.Span);
        switch (leaf.Method)
        {
            case ListMethod.ReadFile:
                Read(answer, path, lists.List(leaf.Items!));
                break;
            case ListMethod.WriteFile:
                Write(answer, path, lists.List(leaf.Items!), SystemCall.OpenToWrite);
                break;
            case ListMethod.AppendFile:
                Write(answer, path, lists.List(leaf.Items!), SystemCall.OpenToAppend);
                break;
            case ListMethod.FileSize:
                Size(answer, path);
                break;
            case ListMethod.RemoveFile:
                Remove(answer, path);
                break;
            case ListMethod.DirectoryEntries:
                _entries.Into(answer, path, lists.List(leaf.Items!));
                break;
            case ListMethod.MakeDirectory:
                MakeDirectory(answer, path);
                break;
            case ListMethod.RemoveDirectory:
                RemoveDirectory(answer, path);
                break;
            default:
                throw new InvalidOperationException($"compiler bug: `{leaf.Method}` is no leaf of files");
        }

        answer.Finish();
    }

    /// <summary>
    /// `Floor::readFile(path, into)`: the file opened to read, a directory answering `NotFound`; its bytes measured, and
    /// a file larger than `into` closed and answered `FileTooLarge`, into left as it was. Else every slot
    /// of `into` emptied and zeroed, the file's bytes read from its start into its first slots, the file closed, the
    /// slots it read filled, and the Int answered is how many it read.
    /// </summary>
    private void Read(KernelAnswer answer, MirOperand path, StoredList into)
    {
        var descriptor = OpenFile(answer, path);
        var slots = Frame.Address(lists.Element(into, Frame.Constant(0, State.Int)));
        var size = answer.Kernel(SystemCall.MeasureFile, [descriptor], []);
        var fits = Builder.NewBlock();
        var large = answer.Closing(descriptor, answer.Error(TooLargeName));
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.SignedLessOrEqual, size, lists.Slots(into), null), fits, large));

        Builder.Start(fits);
        lists.Start(into, 0);
        var count = answer.Kernel(SystemCall.ReadFromStart, [descriptor, slots, size], []);
        answer.Kernel(SystemCall.Close, [descriptor], []);
        _counting.Run(ReadAt, answer.Call.Span, State.Int, count, slot => lists.FillSlot(into, slot));
        answer.Side(State.Int, count);
    }

    /// <summary>
    /// `Floor::writeFile(path, bytes)` or `Floor::appendFile(path, bytes)`, <paramref name="open"/> saying which: the
    /// file opened to write from its start or after its bytes, created when it is missing, the bytes of the list before
    /// its first empty slot written in one write, and the file closed. A write that writes fewer bytes than it was given
    /// has met a full disk, the machine failing under the program, and crashes it.
    /// </summary>
    private void Write(KernelAnswer answer, MirOperand path, StoredList bytes, SystemCall open)
    {
        var descriptor = answer.Kernel(open, [path], answer.Failures(KernelAnswer.Missing, KernelAnswer.Refused));
        var count = Frame.Temporary(State.Int, lists.Position(bytes));
        var from = Frame.Address(lists.Element(bytes, Frame.Constant(0, State.Int)));
        var written = answer.Kernel(SystemCall.WriteBytes, [descriptor, from, count], []);
        var whole = Builder.NewBlock();
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.Equal, written, count, null), whole, answer.Crash()));

        Builder.Start(whole);
        answer.Kernel(SystemCall.Close, [descriptor], []);
        answer.Side(State.Unit, null);
    }

    /// <summary>
    /// `Floor::fileSize(path)`: the file opened to read, a directory answering `NotFound`; its bytes measured, the file
    /// closed, and the Int answered is its bytes.
    /// </summary>
    private void Size(KernelAnswer answer, MirOperand path)
    {
        var descriptor = OpenFile(answer, path);
        var size = answer.Kernel(SystemCall.MeasureFile, [descriptor], []);
        answer.Kernel(SystemCall.Close, [descriptor], []);
        answer.Side(State.Int, size);
    }

    /// <summary>
    /// The descriptor of the file at <paramref name="path"/>, opened to read. Linux opens a directory to read too, so a
    /// read of no byte probes it: a directory refuses the read, and the leaf closes it and answers `NotFound`. The probe
    /// reads into a word of its own, which it never writes.
    /// </summary>
    private MirOperand OpenFile(KernelAnswer answer, MirOperand path)
    {
        var descriptor = answer.Kernel(SystemCall.OpenToRead, [path], answer.Failures(KernelAnswer.Missing, KernelAnswer.Refused));
        var directory = answer.Closing(descriptor, answer.Error(KernelAnswer.NotFoundName));
        var probe = Frame.Address(Frame.StoredLocal(null, State.Int));
        answer.Kernel(SystemCall.ReadFromStart, [descriptor, probe, Frame.Constant(0, State.Int)], [new MirFailure(KernelError.IsDirectory, directory)]);
        return descriptor;
    }

    /// <summary>`Floor::removeFile(path)`: the file removed, which a directory is not.</summary>
    private void Remove(KernelAnswer answer, MirOperand path)
    {
        answer.Kernel(SystemCall.RemoveFile, [path], answer.Failures(KernelAnswer.Missing, KernelAnswer.Refused));
        answer.Side(State.Unit, null);
    }

    /// <summary>
    /// `Floor::makeDirectory(path)`: a directory made at the path. Something at the path already answers `Exists`, and
    /// no directory to make it in `NotFound`.
    /// </summary>
    private void MakeDirectory(KernelAnswer answer, MirOperand path)
    {
        var failures = answer.Failures(KernelAnswer.Missing, KernelAnswer.Refused);
        var exists = new MirFailure(KernelError.Exists, answer.Error(ExistsName));
        answer.Kernel(SystemCall.MakeDirectory, [path], [.. failures, exists]);
        answer.Side(State.Unit, null);
    }

    /// <summary>
    /// `Floor::removeDirectory(path)`: the directory at the path removed, which must hold no entry, else it answers
    /// `NotEmpty`; Linux answers so by either of two numbers.
    /// </summary>
    private void RemoveDirectory(KernelAnswer answer, MirOperand path)
    {
        var failures = answer.Failures(KernelAnswer.Missing, KernelAnswer.Refused);
        var notEmpty = answer.Error(NotEmptyName);
        answer.Kernel(SystemCall.RemoveDirectory, [path], [.. failures, new MirFailure(KernelError.NotEmpty, notEmpty), new MirFailure(KernelError.Exists, notEmpty)]);
        answer.Side(State.Unit, null);
    }

    /// <summary>
    /// The address of a copy of the path <paramref name="list"/> holds, a list of bytes: a list one slot longer, every
    /// slot zeroed, each filled slot of the path's copied into the same slot, so its bytes end at a 0 byte before the
    /// copy ends.
    /// </summary>
    private MirOperand Path(StoredList path, HirSpan at)
    {
        var type = new ListType(path.Type.Element, new ValueArgument(path.Type.StoredCapacity + 1));
        var ended = new StoredList(Frame.StoredLocal(null, type), type);
        lists.Start(ended, 0);
        lists.Visit(at, path, slot => stored.Moved(path.Type.Element, lists.Element(path, slot), lists.Element(ended, slot)));
        return Frame.Address(lists.Element(ended, Frame.Constant(0, State.Int)));
    }
}
