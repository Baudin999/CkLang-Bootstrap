using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// What one call of a leaf of files, directories or epoll answers, written at <see cref="At"/>, a value of <see cref="Union"/>. The leaf's
/// path runs block after block, and each block it may leave it for, an error side, a close before one, or the crash,
/// is made when the path first names it and built once the path is done: <see cref="Finish"/> builds them, each going
/// on to <see cref="Join"/>, where the builder goes on. Each of its calls of the kernel writes its answer into a word
/// local of its own.
/// </summary>
public sealed class KernelAnswer
{
    /// <summary>The error of a path at which nothing lies: no file, or no directory where one is wanted.</summary>
    public const string NotFoundName = "NotFound";

    /// <summary>The error of a path the kernel refuses the program.</summary>
    public const string NoAccessName = "NoAccess";

    /// <summary>The error of a file epoll cannot watch, as a regular file, which is always ready.</summary>
    public const string NotPollableName = "NotPollable";

    /// <summary>The failures of the kernel that mean nothing is at the path a call names.</summary>
    public static readonly IReadOnlyList<KernelError> Missing = [KernelError.NoEntry, KernelError.NotDirectory, KernelError.IsDirectory];

    /// <summary>The failures of the kernel that mean it refuses the program what the call asks at the path.</summary>
    public static readonly IReadOnlyList<KernelError> Refused = [KernelError.Denied, KernelError.NotPermitted, KernelError.ReadOnly, KernelError.Busy];

    private readonly IStoredTranslation _stored;
    private readonly List<(MirBlockId Block, Action Build)> _later = [];
    private readonly Dictionary<string, MirBlockId> _errors = new(StringComparer.Ordinal);
    private MirBlockId? _crash;

    public KernelAnswer(IStoredTranslation stored, HirCall call, UnionType union, MirPlace at)
    {
        _stored = stored;
        Call = call;
        Union = union;
        At = at;
        Join = stored.Frame.Builder.NewBlock();
    }

    public HirCall Call { get; }

    public UnionType Union { get; }

    public MirPlace At { get; }

    public MirBlockId Join { get; }

    private MirFunctionBuilder Builder => _stored.Frame.Builder;

    /// <summary>
    /// A call of the kernel, <paramref name="call"/> on <paramref name="operands"/>, which goes on from each of
    /// <paramref name="failures"/> at its block and from any other at the crash; answers the word it answered.
    /// </summary>
    public MirOperand Kernel(SystemCall call, IReadOnlyList<MirOperand> operands, IReadOnlyList<MirFailure> failures)
    {
        var answered = _stored.Frame.NewLocal(null, _stored.Frame.State.Int);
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
            _stored.Data.Sided(At, Union, Side(name));
            Builder.Seal(new MirGoto(Join));
        });
        _errors[name] = block;
        return block;
    }

    /// <summary>The side of <paramref name="type"/> written, its value <paramref name="value"/> when it holds one, and on to <see cref="Join"/>.</summary>
    public void Side(CkType type, MirOperand? value)
    {
        var payload = _stored.Data.Sided(At, Union, type);
        if (value is not null)
        {
            _stored.Put(type, payload, value);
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

        var log = Failure(Call);
        crash = Later(() => Builder.Seal(new MirRaise(RaiseKind.MachineFailed, log)));
        _crash = crash;
        return crash;
    }

    /// <summary>
    /// What the crash of a leaf's call <paramref name="call"/> logs: where the leaf is called and that the machine failed
    /// under it.
    /// </summary>
    public static string Failure(HirCall call)
    {
        var written = Spans.Written(call);
        var (line, column) = written.File.Position(written.Span.Start);
        return $"{written.File.Shown}:{line}:{column}: {Spans.Text(written)} failed: the machine failed under it";
    }
}
