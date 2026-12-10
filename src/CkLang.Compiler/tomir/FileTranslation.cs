using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The Floor leaves of files, each over the whole file its path names, each answering a union it writes where its call's
/// value goes. A leaf opens what it works on, if it opens it, and closes it again before it answers, so no descriptor
/// outlives it. The path is the bytes of its list before its first empty slot, copied into a list one slot longer whose
/// slots start zeroed, so the kernel reads it to a 0 byte that lies inside the copy. A failure of the kernel that means
/// nothing is at the path answers the stdlib's `NotFound`, one that means the kernel refuses the program answers
/// `NoAccess`, and any other crashes the program: the machine failed under it.
/// </summary>
public sealed class FileTranslation(IStoredTranslation stored, ListTranslation lists)
{
    /// <summary>What the leaves write their answers and their sides with.</summary>
    private IStoredTranslation Stored => stored;

    /// <summary>The error of a path at which nothing lies: no file, or no directory where one is wanted.</summary>
    private const string NotFoundName = "NotFound";

    /// <summary>The error of a path the kernel refuses the program.</summary>
    private const string NoAccessName = "NoAccess";

    /// <summary>The error of a file that holds more bytes than the list it is read into has slots.</summary>
    private const string TooLargeName = "FileTooLarge";

    /// <summary>The slot a read marks filled, counted up to the bytes it read.</summary>
    private const string ReadAt = "read.at";

    /// <summary>The failures of the kernel that mean nothing is at the path a call names.</summary>
    private static readonly IReadOnlyList<KernelError> Missing = [KernelError.NoEntry, KernelError.NotDirectory, KernelError.IsDirectory];

    /// <summary>The failures of the kernel that mean it refuses the program what the call asks at the path.</summary>
    private static readonly IReadOnlyList<KernelError> Refused = [KernelError.Denied, KernelError.NotPermitted, KernelError.ReadOnly, KernelError.Busy];

    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;
    private MirFunctionBuilder Builder => stored.Frame.Builder;

    /// <summary>Whether <paramref name="method"/> is a leaf of files.</summary>
    public static bool Works(ListMethod method) =>
        method is ListMethod.ReadFile or ListMethod.WriteFile or ListMethod.AppendFile or ListMethod.FileSize or ListMethod.RemoveFile;

    /// <summary><paramref name="call"/>, a call of a leaf of files, run, and the union it answers written at <paramref name="at"/>.</summary>
    public void Into(HirCall call, MirPlace at)
    {
        var leaf = State.Listed(call)!;
        var answer = new Answer(this, call, (UnionType)State.TypeOf(call), at);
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
    private void Read(Answer answer, MirOperand path, StoredList into)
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
        new Counting(Frame).Run(ReadAt, answer.Call.Span, State.Int, count, slot => lists.FillSlot(into, slot));
        answer.Side(State.Int, count);
    }

    /// <summary>
    /// `Floor::writeFile(path, bytes)` or `Floor::appendFile(path, bytes)`, <paramref name="open"/> saying which: the
    /// file opened to write from its start or after its bytes, created when it is missing, the bytes of the list before
    /// its first empty slot written in one write, and the file closed. A write that writes fewer bytes than it was given
    /// has met a full disk, the machine failing under the program, and crashes it.
    /// </summary>
    private void Write(Answer answer, MirOperand path, StoredList bytes, SystemCall open)
    {
        var descriptor = answer.Kernel(open, [path], answer.Failures(Missing, Refused));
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
    private void Size(Answer answer, MirOperand path)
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
    private MirOperand OpenFile(Answer answer, MirOperand path)
    {
        var descriptor = answer.Kernel(SystemCall.OpenToRead, [path], answer.Failures(Missing, Refused));
        var directory = answer.Closing(descriptor, answer.Error(NotFoundName));
        var probe = Frame.Address(Frame.StoredLocal(null, State.Int));
        answer.Kernel(SystemCall.ReadFromStart, [descriptor, probe, Frame.Constant(0, State.Int)], [new MirFailure(KernelError.IsDirectory, directory)]);
        return descriptor;
    }

    /// <summary>`Floor::removeFile(path)`: the file removed, which a directory is not.</summary>
    private void Remove(Answer answer, MirOperand path)
    {
        answer.Kernel(SystemCall.RemoveFile, [path], answer.Failures(Missing, Refused));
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

    /// <summary>
    /// What one call of a leaf of files answers, written at <see cref="At"/>, a value of <see cref="Union"/>. The leaf's
    /// path runs block after block, and each block it may leave it for, an error side, a close before one, or the crash,
    /// is made when the path first names it and built once the path is done: <see cref="Finish"/> builds them, each going
    /// on to <see cref="Join"/>, where the builder goes on. Each of its calls of the kernel writes its answer into a word
    /// local of its own.
    /// </summary>
    private sealed class Answer
    {
        private readonly FileTranslation _files;
        private readonly List<(MirBlockId Block, Action Build)> _later = [];
        private readonly Dictionary<string, MirBlockId> _errors = new(StringComparer.Ordinal);
        private MirBlockId? _crash;

        public Answer(FileTranslation files, HirCall call, UnionType union, MirPlace at)
        {
            _files = files;
            Call = call;
            Union = union;
            At = at;
            Join = files.Builder.NewBlock();
        }

        public HirCall Call { get; }

        public UnionType Union { get; }

        public MirPlace At { get; }

        public MirBlockId Join { get; }

        private MirFunctionBuilder Builder => _files.Builder;

        /// <summary>
        /// A call of the kernel, <paramref name="call"/> on <paramref name="operands"/>, which goes on from each of
        /// <paramref name="failures"/> at its block and from any other at the crash; answers the word it answered.
        /// </summary>
        public MirOperand Kernel(SystemCall call, IReadOnlyList<MirOperand> operands, IReadOnlyList<MirFailure> failures)
        {
            var answered = _files.Frame.NewLocal(null, _files.State.Int);
            var next = Builder.NewBlock();
            Builder.Seal(new MirSystemCall(call, operands, answered, next) { Failures = failures, Failed = Crash() });
            Builder.Start(next);
            return new MirRead(answered);
        }

        /// <summary>The failures of <paramref name="missing"/> going on at `NotFound`, and those of <paramref name="refused"/> at `NoAccess`.</summary>
        public IReadOnlyList<MirFailure> Failures(IReadOnlyList<KernelError> missing, IReadOnlyList<KernelError> refused)
        {
            var notFound = Error(NotFoundName);
            var noAccess = Error(NoAccessName);
            return [.. missing.Select(error => new MirFailure(error, notFound)), .. refused.Select(error => new MirFailure(error, noAccess))];
        }

        /// <summary>A block that closes <paramref name="descriptor"/> and then goes on at <paramref name="then"/>.</summary>
        public MirBlockId Closing(MirOperand descriptor, MirBlockId then)
        {
            return Later(() =>
            {
                var closed = Builder.NewBlock();
                Builder.Seal(new MirSystemCall(SystemCall.Close, [descriptor], null, closed) { Failed = Crash() });
                Builder.Start(closed);
                Builder.Seal(new MirGoto(then));
            });
        }

        /// <summary>The block that writes the error side <paramref name="name"/>, which carries nothing, and goes on at <see cref="Join"/>.</summary>
        public MirBlockId Error(string name)
        {
            if (_errors.TryGetValue(name, out var block))
            {
                return block;
            }

            block = Later(() =>
            {
                _files.Stored.Data.Sided(At, Union, Side(name));
                Builder.Seal(new MirGoto(Join));
            });
            _errors[name] = block;
            return block;
        }

        /// <summary>The side of <paramref name="type"/> written, its value <paramref name="value"/> when it holds one, and on to <see cref="Join"/>.</summary>
        public void Side(CkType type, MirOperand? value)
        {
            var payload = _files.Stored.Data.Sided(At, Union, type);
            if (value is not null)
            {
                _files.Stored.Put(type, payload, value);
            }

            Builder.Seal(new MirGoto(Join));
        }

        /// <summary>Every block the path named and left for, built, and the builder at <see cref="Join"/>.</summary>
        public void Finish()
        {
            for (var next = 0; next < _later.Count; next++)
            {
                var (block, build) = _later[next];
                Builder.Start(block);
                build();
            }

            Builder.Start(Join);
        }

        /// <summary>The record side of <see cref="Union"/> the stdlib names <paramref name="name"/>.</summary>
        private RecordType Side(string name) => Union.Cases.OfType<RecordType>().Single(side => side.Declared == name);

        /// <summary>A block <paramref name="build"/> builds once the path is done.</summary>
        private MirBlockId Later(Action build)
        {
            var block = Builder.NewBlock();
            _later.Add((block, build));
            return block;
        }

        /// <summary>
        /// The block that crashes the program, which nothing traps, once it logs where the leaf is called and that the
        /// machine failed under it: `LinuxDisk.ck:7:4: Floor::readFile(path, into) failed: the machine failed under it`.
        /// </summary>
        public MirBlockId Crash()
        {
            if (_crash is { } crash)
            {
                return crash;
            }

            var written = Spans.Written(Call);
            var (line, column) = written.File.Position(written.Span.Start);
            var log = $"{written.File.Shown}:{line}:{column}: {Spans.Text(written)} failed: the machine failed under it";
            crash = Later(() => Builder.Seal(new MirRaise(RaiseKind.MachineFailed, log)));
            _crash = crash;
            return crash;
        }
    }
}
