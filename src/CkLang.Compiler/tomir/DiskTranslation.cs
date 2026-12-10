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
    /// <summary>What the leaves write their answers and their sides with.</summary>
    private IStoredTranslation Stored => stored;

    /// <summary>The error of a path at which nothing lies: no file, or no directory where one is wanted.</summary>
    private const string NotFoundName = "NotFound";

    /// <summary>The error of a path the kernel refuses the program.</summary>
    private const string NoAccessName = "NoAccess";

    /// <summary>The error of a file that holds more bytes than the list it is read into has slots.</summary>
    private const string TooLargeName = "FileTooLarge";

    /// <summary>The error of a path at which something lies already.</summary>
    private const string ExistsName = "Exists";

    /// <summary>The error of a directory that holds entries.</summary>
    private const string NotEmptyName = "NotEmpty";

    /// <summary>The error of a directory that holds more entries than the list has slots.</summary>
    private const string TooManyName = "TooMany";

    /// <summary>The error of an entry whose name holds more bytes than a slot's string.</summary>
    private const string NameTooLongName = "NameTooLong";

    /// <summary>The field of `TooMany` that holds the entries the directory holds.</summary>
    private const string EntriesField = "entries";

    /// <summary>The bytes of the buffer a directory's entries are read into, a batch at a time: more than one entry's most.</summary>
    private const int EntriesBytes = 1024;

    /// <summary>Where an entry's length, a u16, and its name, which ends at a 0 byte, lie in it, as Linux's linux_dirent64 lays it out.</summary>
    private const int EntryLengthAt = 16;

    private const int EntryNameAt = 19;

    /// <summary>The byte `.`, which the names `.` and `..` an entries' read leaves out are made of.</summary>
    private const int Dot = '.';

    /// <summary>The count of the entries a directory's read finds, and of those it writes.</summary>
    private const string EntriesCount = "entries.count";

    /// <summary>The slot of a name a directory's read copies.</summary>
    private const string NameAt = "name.at";

    /// <summary>The field of `NameTooLong` that holds the bytes of the name.</summary>
    private const string BytesField = "bytes";

    /// <summary>The slot a read marks filled, counted up to the bytes it read.</summary>
    private const string ReadAt = "read.at";

    /// <summary>The failures of the kernel that mean nothing is at the path a call names.</summary>
    private static readonly IReadOnlyList<KernelError> Missing = [KernelError.NoEntry, KernelError.NotDirectory, KernelError.IsDirectory];

    /// <summary>The failures of the kernel that mean it refuses the program what the call asks at the path.</summary>
    private static readonly IReadOnlyList<KernelError> Refused = [KernelError.Denied, KernelError.NotPermitted, KernelError.ReadOnly, KernelError.Busy];

    private readonly Counting _counting = new(stored.Frame);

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
            case ListMethod.DirectoryEntries:
                Entries(answer, path, lists.List(leaf.Items!));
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
        _counting.Run(ReadAt, answer.Call.Span, State.Int, count, slot => lists.FillSlot(into, slot));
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
    /// `Floor::makeDirectory(path)`: a directory made at the path. Something at the path already answers `Exists`, and
    /// no directory to make it in `NotFound`.
    /// </summary>
    private void MakeDirectory(Answer answer, MirOperand path)
    {
        var failures = answer.Failures(Missing, Refused);
        var exists = new MirFailure(KernelError.Exists, answer.Error(ExistsName));
        answer.Kernel(SystemCall.MakeDirectory, [path], [.. failures, exists]);
        answer.Side(State.Unit, null);
    }

    /// <summary>
    /// `Floor::removeDirectory(path)`: the directory at the path removed, which must hold no entry, else it answers
    /// `NotEmpty`; Linux answers so by either of two numbers.
    /// </summary>
    private void RemoveDirectory(Answer answer, MirOperand path)
    {
        var failures = answer.Failures(Missing, Refused);
        var notEmpty = answer.Error(NotEmptyName);
        answer.Kernel(SystemCall.RemoveDirectory, [path], [.. failures, new MirFailure(KernelError.NotEmpty, notEmpty), new MirFailure(KernelError.Exists, notEmpty)]);
        answer.Side(State.Unit, null);
    }

    /// <summary>
    /// `Floor::directoryEntries(path, into)`: the directory opened and its entries walked twice. The first walk counts
    /// them and measures each name, and a name longer than a slot's string closes it and answers `NameTooLong` with the
    /// name's bytes, and more entries than `into` has slots `TooMany` with their count, `into` left as it was. Else the
    /// directory goes back to its first entry, every slot of `into` is emptied, and the second walk writes each name into
    /// the next slot and fills it; it passes over an entry that no longer fits, made since the first walk. The directory
    /// is closed, and the Int answered is how many names it wrote.
    /// </summary>
    private void Entries(Answer answer, MirOperand path, StoredList into)
    {
        var slot = (ListType)DistinctType.Stored(into.Type.Element);
        var longest = Frame.Constant(slot.StoredCapacity, State.Int);
        var descriptor = answer.Kernel(SystemCall.OpenDirectory, [path], answer.Failures(Missing, Refused));
        var buffer = Buffer(slot.Element);
        var found = _counting.Counter(EntriesCount, answer.Call.Span, State.Int);
        Walk(answer, descriptor, buffer, (name, length) =>
        {
            Increment(found);
            var fits = Builder.NewBlock();
            var tooLong = answer.Closing(descriptor, answer.Error(NameTooLongName, BytesField, length));
            Builder.Seal(new MirBranch(new MirCompare(FloorOperation.SignedLessOrEqual, length, longest, null), fits, tooLong));
            Builder.Start(fits);
        });
        var few = Builder.NewBlock();
        var count = Frame.Temporary(State.Int, new MirUse(new MirRead(found)));
        var tooMany = answer.Closing(descriptor, answer.Error(TooManyName, EntriesField, count));
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.SignedLessOrEqual, count, lists.Slots(into), null), few, tooMany));

        Builder.Start(few);
        answer.Kernel(SystemCall.RewindDirectory, [descriptor], []);
        lists.Start(into, 0);
        var written = _counting.Counter(EntriesCount, answer.Call.Span, State.Int);
        Walk(answer, descriptor, buffer, (name, length) => Copy(answer, into, slot, written, buffer, name, length));
        answer.Kernel(SystemCall.Close, [descriptor], []);
        answer.Side(State.Int, Frame.Temporary(State.Int, new MirUse(new MirRead(written))));
    }

    /// <summary>
    /// The name of <paramref name="length"/> bytes at <paramref name="name"/> in <paramref name="buffer"/> written into
    /// slot <paramref name="written"/> of <paramref name="into"/>, a list of <paramref name="slot"/>, and that slot filled
    /// and counted, when the slot is in the list and the name fits it.
    /// </summary>
    private void Copy(Answer answer, StoredList into, ListType slot, MirLocal written, StoredList buffer, MirOperand name, MirOperand length)
    {
        var inside = Builder.NewBlock();
        var fits = Builder.NewBlock();
        var done = Builder.NewBlock();
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.SignedLess, new MirRead(written), lists.Slots(into), null), inside, done));

        Builder.Start(inside);
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.SignedLessOrEqual, length, Frame.Constant(slot.StoredCapacity, State.Int), null), fits, done));

        Builder.Start(fits);
        var at = Frame.Temporary(State.Int, new MirUse(new MirRead(written)));
        var entry = new StoredList(lists.Element(into, at), slot);
        lists.Start(entry, 0);
        _counting.Run(NameAt, answer.Call.Span, State.Int, length, index =>
        {
            var from = Frame.Temporary(State.Int, new MirLeaf(FloorOperation.Add, State.Int.Format, [name, index], null));
            var letter = Frame.Temporary(slot.Element, stored.Loaded(slot.Element, lists.Element(buffer, from)));
            stored.Put(slot.Element, lists.Element(entry, index), letter);
            lists.FillSlot(entry, index);
        });
        lists.FillSlot(into, at);
        Increment(written);
        Builder.Seal(new MirGoto(done));

        Builder.Start(done);
    }

    /// <summary>
    /// A walk over every entry of the directory of <paramref name="descriptor"/> but `.` and `..`, from where its
    /// descriptor stands: batch after batch read into <paramref name="buffer"/> until a read answers no byte, and in each
    /// batch, entry after entry, <paramref name="each"/> runs at the index of its name in the buffer and the name's bytes,
    /// counted to the 0 byte that ends it. The builder goes on after the walk.
    /// </summary>
    private void Walk(Answer answer, MirOperand descriptor, StoredList buffer, Action<MirOperand, MirOperand> each)
    {
        var start = Frame.Address(lists.Element(buffer, Frame.Constant(0, State.Int)));
        var batch = Builder.NewBlock();
        var done = Builder.NewBlock();
        Builder.Seal(new MirGoto(batch));

        Builder.Start(batch);
        var read = answer.Kernel(SystemCall.ReadEntries, [descriptor, start, Frame.Constant(EntriesBytes, State.Int)], []);
        var entries = Builder.NewBlock();
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.Equal, read, Frame.Constant(0, State.Int), null), done, entries));

        Builder.Start(entries);
        var offset = Frame.NewLocal(null, State.Int);
        Frame.Assign(offset, Frame.Constant(0, State.Int));
        var next = Builder.NewBlock();
        var entry = Builder.NewBlock();
        Builder.Seal(new MirGoto(next));

        Builder.Start(next);
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.SignedLess, new MirRead(offset), read, null), entry, batch));

        Builder.Start(entry);
        var low = Byte(buffer, new MirRead(offset), EntryLengthAt);
        var high = Byte(buffer, new MirRead(offset), EntryLengthAt + 1);
        var shifted = Frame.Temporary(State.Int, new MirLeaf(FloorOperation.Multiply, State.Int.Format, [high, Frame.Constant(256, State.Int)], null));
        var span = Frame.Temporary(State.Int, new MirLeaf(FloorOperation.Add, State.Int.Format, [low, shifted], null));
        var name = Frame.Temporary(State.Int, new MirLeaf(FloorOperation.Add, State.Int.Format, [new MirRead(offset), Frame.Constant(EntryNameAt, State.Int)], null));
        var length = Measured(buffer, name);
        var kept = Builder.NewBlock();
        var passed = Builder.NewBlock();
        Dots(buffer, name, length, kept, passed);

        Builder.Start(kept);
        each(name, length);
        Builder.Seal(new MirGoto(passed));

        Builder.Start(passed);
        Frame.Assign(offset, new MirLeaf(FloorOperation.Add, State.Int.Format, [new MirRead(offset), span], null));
        Builder.Seal(new MirGoto(next));

        Builder.Start(done);
    }

    /// <summary>The bytes of the name at <paramref name="name"/> in <paramref name="buffer"/>, counted to the 0 byte that ends it.</summary>
    private MirOperand Measured(StoredList buffer, MirOperand name)
    {
        var length = Frame.NewLocal(null, State.Int);
        Frame.Assign(length, Frame.Constant(0, State.Int));
        var test = Builder.NewBlock();
        var longer = Builder.NewBlock();
        var ended = Builder.NewBlock();
        Builder.Seal(new MirGoto(test));

        Builder.Start(test);
        var at = Frame.Temporary(State.Int, new MirLeaf(FloorOperation.Add, State.Int.Format, [name, new MirRead(length)], null));
        var letter = Byte(buffer, at, 0);
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.NotEqual, letter, Frame.Constant(0, State.Int), null), longer, ended));

        Builder.Start(longer);
        Increment(length);
        Builder.Seal(new MirGoto(test));

        Builder.Start(ended);
        return Frame.Temporary(State.Int, new MirUse(new MirRead(length)));
    }

    /// <summary>
    /// Goes on at <paramref name="passed"/> when the name at <paramref name="name"/>, of <paramref name="length"/> bytes,
    /// is `.` or `..`, and at <paramref name="kept"/> for any other name.
    /// </summary>
    private void Dots(StoredList buffer, MirOperand name, MirOperand length, MirBlockId kept, MirBlockId passed)
    {
        var dotted = Builder.NewBlock();
        var two = Builder.NewBlock();
        var second = Builder.NewBlock();
        var first = Byte(buffer, name, 0);
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.Equal, first, Frame.Constant(Dot, State.Int), null), dotted, kept));

        Builder.Start(dotted);
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.Equal, length, Frame.Constant(1, State.Int), null), passed, two));

        Builder.Start(two);
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.Equal, length, Frame.Constant(2, State.Int), null), second, kept));

        Builder.Start(second);
        var next = Byte(buffer, name, 1);
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.Equal, next, Frame.Constant(Dot, State.Int), null), passed, kept));
    }

    /// <summary>The byte <paramref name="past"/> bytes after index <paramref name="at"/> of <paramref name="buffer"/>, as an Int.</summary>
    private MirOperand Byte(StoredList buffer, MirOperand at, int past)
    {
        var index = Frame.Temporary(State.Int, new MirLeaf(FloorOperation.Add, State.Int.Format, [at, Frame.Constant(past, State.Int)], null));
        return Frame.Temporary(State.Int, stored.Loaded(buffer.Type.Element, lists.Element(buffer, index)));
    }

    /// <summary>A list of <paramref name="bytes"/>, the byte type, in the frame that a directory's entries are read into.</summary>
    private StoredList Buffer(CkType bytes)
    {
        var type = new ListType(bytes, new ValueArgument(EntriesBytes));
        return new StoredList(Frame.StoredLocal(null, type), type);
    }

    /// <summary><paramref name="counter"/> one more, which counts entries or bytes of a directory and never nears the Int's greatest value.</summary>
    private void Increment(MirLocal counter) =>
        Frame.Assign(counter, new MirLeaf(FloorOperation.Add, State.Int.Format, [new MirRead(counter), Frame.Constant(1, State.Int)], null));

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
        private readonly DiskTranslation _files;
        private readonly List<(MirBlockId Block, Action Build)> _later = [];
        private readonly Dictionary<string, MirBlockId> _errors = new(StringComparer.Ordinal);
        private MirBlockId? _crash;

        public Answer(DiskTranslation files, HirCall call, UnionType union, MirPlace at)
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

        /// <summary>
        /// A block that writes the error side <paramref name="name"/>, its field <paramref name="field"/> holding
        /// <paramref name="value"/>, and goes on at <see cref="Join"/>.
        /// </summary>
        public MirBlockId Error(string name, string field, MirOperand value)
        {
            return Later(() =>
            {
                var error = Side(name);
                var payload = _files.Stored.Data.Sided(At, Union, error);
                _files.Stored.Put(_files.State.Int, _files.Frame.Field(payload, error, field).At, value);
                Builder.Seal(new MirGoto(Join));
            });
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
