using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The Floor leaf `directoryEntries`: a directory's entries read, a batch at a time, into a buffer in the frame, and
/// walked record by record. The target lays each record out; the walk names its span and where its name starts, and
/// reads the name's bytes to the 0 byte that ends it.
/// </summary>
public sealed class DirectoryEntries(IStoredTranslation stored, ListTranslation lists)
{
    /// <summary>The error of a directory that holds more entries than the list has slots.</summary>
    private const string TooManyName = "TooMany";

    /// <summary>The error of an entry whose name holds more bytes than a slot's string.</summary>
    private const string NameTooLongName = "NameTooLong";

    /// <summary>
    /// The bytes of the buffer a directory's entries are read into, a batch at a time: the program's own choice, more
    /// than the most one entry takes.
    /// </summary>
    private const int EntriesBytes = 1024;

    /// <summary>The byte `.`, which the names `.` and `..` an entries' read leaves out are made of.</summary>
    private const int Dot = '.';

    /// <summary>The count of the entries a directory's read finds, and of those it writes.</summary>
    private const string EntriesCount = "entries.count";

    /// <summary>The slot of a name a directory's read copies.</summary>
    private const string NameAt = "name.at";

    private readonly Counting _counting = new(stored.Frame);

    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;
    private MirFunctionBuilder Builder => stored.Frame.Builder;

    /// <summary>
    /// `Floor::directoryEntries(path, into)`: the directory opened and its entries walked twice. The first walk counts
    /// them and measures each name, and a name longer than a slot's string closes it and answers `NameTooLong`, and more
    /// entries than `into` has slots `TooMany`, `into` left as it was. Else the
    /// directory goes back to its first entry, every slot of `into` is emptied, and the second walk writes each name into
    /// the next slot and fills it; it passes over an entry that no longer fits, made since the first walk. The directory
    /// is closed, and the Int answered is how many names it wrote.
    /// </summary>
    public void Into(KernelAnswer answer, MirOperand path, StoredList into)
    {
        var slot = (ListType)DistinctType.Stored(into.Type.Element);
        var longest = Frame.Constant(slot.StoredCapacity, State.Int);
        var descriptor = answer.Kernel(SystemCall.OpenDirectory, [path], answer.Failures(KernelAnswer.Missing, KernelAnswer.Refused));
        var buffer = Buffer(slot.Element);
        var found = _counting.Counter(EntriesCount, answer.Call.Span, State.Int);
        Walk(answer, descriptor, buffer, (name, length) =>
        {
            Increment(found);
            var fits = Builder.NewBlock();
            var tooLong = answer.Closing(descriptor, answer.Error(NameTooLongName));
            Builder.Seal(new MirBranch(new MirCompare(FloorOperation.SignedLessOrEqual, length, longest, null), fits, tooLong));
            Builder.Start(fits);
        });
        var few = Builder.NewBlock();
        var count = Frame.Temporary(State.Int, new MirUse(new MirRead(found)));
        var tooMany = answer.Closing(descriptor, answer.Error(TooManyName));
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
    private void Copy(KernelAnswer answer, StoredList into, ListType slot, MirLocal written, StoredList buffer, MirOperand name, MirOperand length)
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
    private void Walk(KernelAnswer answer, MirOperand descriptor, StoredList buffer, Action<MirOperand, MirOperand> each)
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
        var record = lists.Element(buffer, new MirRead(offset));
        var span = Frame.Temporary(State.Int, new MirEntrySpan(record));
        var name = Frame.Temporary(State.Int, new MirEntryName(new MirRead(offset)));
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
}
