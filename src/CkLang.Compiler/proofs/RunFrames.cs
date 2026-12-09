using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The frames of one run, each call it follows above its caller's: the function each runs, the call in its caller that
/// the word it returns goes back to, the block it is in, and the word and the address each of its locals holds, none
/// until the run writes one. A run may follow a million calls deep, so the frames lie one after another in arrays the
/// run grows and reuses, and a call adds no object of its own.
/// </summary>
public sealed class RunFrames
{
    private const int FirstLocals = 16;
    private const int FirstFrames = 16;

    private Int128[] _words = new Int128[FirstLocals];
    private bool[] _written = new bool[FirstLocals];
    private IReadOnlyList<MirStep>?[] _addresses = new IReadOnlyList<MirStep>?[FirstLocals];
    private Frame[] _frames = new Frame[FirstFrames];
    private int _count;

    /// <summary>One frame: the function it runs, the call it answers, null for the run's first, where its locals start, and the block it is in.</summary>
    private struct Frame
    {
        public MirFunction Function;
        public MirCall? Call;
        public int Base;
        public int At;
    }

    /// <summary>Whether a frame is left.</summary>
    public bool Any => _count > 0;

    /// <summary>The function the top frame runs.</summary>
    public MirFunction Function => _frames[_count - 1].Function;

    /// <summary>The call the top frame answers, or null for the frame the run starts with.</summary>
    public MirCall? Call => _frames[_count - 1].Call;

    /// <summary>The index of the block the top frame is in.</summary>
    public int At
    {
        get => _frames[_count - 1].At;
        set => _frames[_count - 1].At = value;
    }

    /// <summary>A frame on top that runs <paramref name="function"/> for <paramref name="call"/> from its entry, its locals holding nothing yet.</summary>
    public void Push(MirFunction function, MirCall? call)
    {
        var start = 0;
        if (_count > 0)
        {
            var top = _frames[_count - 1];
            start = top.Base + top.Function.Locals.Count;
        }

        var end = start + function.Locals.Count;
        if (end > _words.Length)
        {
            var size = Math.Max(end, _words.Length * 2);
            Array.Resize(ref _words, size);
            Array.Resize(ref _written, size);
            Array.Resize(ref _addresses, size);
        }

        if (_count == _frames.Length)
        {
            Array.Resize(ref _frames, _frames.Length * 2);
        }

        Array.Clear(_written, start, function.Locals.Count);
        Array.Clear(_addresses, start, function.Locals.Count);
        _frames[_count] = new Frame { Function = function, Call = call, Base = start, At = 0 };
        _count++;
    }

    /// <summary>Takes the top frame off, its caller's on top again.</summary>
    public void Pop() => _count--;

    /// <summary>The word <paramref name="local"/> of the top frame holds, or null where the run wrote none.</summary>
    public Int128? Word(MirLocal local)
    {
        var slot = _frames[_count - 1].Base + local.Index;
        if (!_written[slot])
        {
            return null;
        }

        return _words[slot];
    }

    /// <summary>Writes <paramref name="word"/> into <paramref name="local"/> of the top frame.</summary>
    public void Write(MirLocal local, Int128 word)
    {
        var slot = _frames[_count - 1].Base + local.Index;
        _words[slot] = word;
        _written[slot] = true;
    }

    /// <summary>The address <paramref name="local"/> of the top frame holds, as steps from where the run's result is stored, or null where it holds none.</summary>
    public IReadOnlyList<MirStep>? Address(MirLocal local) => _addresses[_frames[_count - 1].Base + local.Index];

    /// <summary>Writes the address <paramref name="steps"/> into <paramref name="local"/> of the top frame.</summary>
    public void Point(MirLocal local, IReadOnlyList<MirStep> steps) => _addresses[_frames[_count - 1].Base + local.Index] = steps;
}
