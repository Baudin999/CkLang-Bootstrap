using System.Globalization;
using System.Runtime.InteropServices;
using CkLang.Compiler.Emitters.X86;
using Microsoft.Win32.SafeHandles;

namespace CkLang.CLI;

/// <summary>
/// The test runner's inspector of the stack. It runs a built binary, the very one a user runs, under Linux's ptrace,
/// and measures the deepest stack the run touched: the bytes from the top of the stack the crt committed down to the
/// lowest byte the run changed. It also pauses the run where a compiler test asks, at a function's entry or at its
/// return, and reads the frame's bytes there, or the bytes of a state's static object, there or when the process exits,
/// and it reads the word a function returns, whole, as main's to its test. Nothing in the binary changes, and a run
/// outside a test pays nothing.  How. `/bin/sh` starts the binary: it moves into the run's own working directory, which
/// the inspector makes empty for that run alone and removes once it ends, waits for a line on its stdin, then execs the
/// binary in its own process, so the inspector seizes that process before the program's first instruction. The same
/// pipe carries, after that line, the bytes the test gives the program on its standard input, and then ends, so the
/// program reads them and then the end of its input. The seize may land while the spawn still execs the shell, so the
/// inspector acts only at the exec whose image is the binary. A hardware breakpoint, set in a debug register and in no
/// byte of the code, stops the program at the crt's `ck_enter`, where `_start` has committed the stack, set %rsp to its
/// top and is about to call `ck_entry`. There the inspector paints every byte of the stack's mapping below %rsp with
/// one byte. When the process exits, by return, raise or a fatal signal, the kernel stops it once more with its memory
/// whole, and the inspector finds the lowest byte that no longer holds the paint. The inspector waits for the program
/// on the thread that seized it; it cannot run in process 1, where .NET reaps every child and so takes the program's
/// stops.  Why it is exact to the byte. Every frame lies below the top, so every byte of the stack the program writes
/// is a painted byte. At the exit a byte holds the paint or the last value the program wrote there. The lowest byte the
/// run wrote, W, is the first byte of the last write that covers it, because that write covers no byte below W. One run
/// misses W only when that first byte of the value equals the paint. So the program runs twice, under two paints that
/// differ, and the deeper of the two measurements is the depth. Both runs write the same values: the binary is linked
/// to fixed addresses, which <see cref="ElfFile.FixedAddresses"/> checks, so its code and data lie at the same
/// addresses in both, and the kernel maps the stack at another page in each, which moves every stack address by whole
/// pages and keeps its first byte. The first byte of every value is then the same in both runs and cannot equal both
/// paints, so one run sees W, and neither sees deeper, because no byte below W changes. A program that read a stack
/// byte it never wrote would read the paint; when that changes what the run does, the two runs answer differently and
/// the inspection fails. A copy of a byte the run never wrote carries the paint and holds no value of the program's, so
/// it is no change.  How it pauses. The binary's own table, <see cref="BinaryFrames"/>, names the address of each
/// function's entry code point and of each return's. At the exec the inspector writes a breakpoint, the one byte of
/// `int3`, at each address a pause asks for and at each return of the function whose word it reads, into the traced
/// process's own copy of the code: the kernel copies the page for that process alone, and the file on disk stays as it
/// is. When the program reaches one, the kernel stops it there; the inspector reads the frame's bytes from %rsp, or the
/// function's result from %rax, puts back the byte of every breakpoint no pause still waits for, the one it stopped at
/// among them, and lets the program go on from that very instruction, as the binary holds it. Each pause reads the
/// first time the program reaches its point: at entry, the first call of the function that enters; at return, the first
/// call of it that returns, which is the innermost when calls of it nest. So no breakpoint is ever written twice and
/// the program is never stepped one instruction at a time. A pause stops the program in the kernel and writes no byte
/// of its memory but the breakpoints, so the stack it measures and the values it reads are the run's own. Both runs
/// pause alike, and a byte of a frame that holds another value in each holds the paint, a byte the program never
/// wrote.  How it reads a function's result. A return's code point lies where the word the function returns is in %rax,
/// every bit of it, and its frame is still whole: what follows gives the frame back and returns. The inspector reads
/// the 8 bytes of %rax at the first return of the function the run reaches, as it reads a pause at return: main's, when
/// a test calls main once and takes its word. A run that raises in it, or that the machine cannot give its stack, never
/// reaches that return, so the function returns nothing. Both runs read the word, and a byte of it that differs between
/// them came from the paint.  How it reads a state. A state is one static object at an address the binary fixes, which
/// its table of states, <see cref="BinaryStates"/>, names with its bytes and the runs of them the program holds a value
/// of as it starts. The stop that reads it reads those bytes from the traced process's memory, at a function's entry or
/// return as a frame is read, or at the process's exit, where the kernel stops it once more with its memory whole. At
/// `ck_enter` the inspector paints every other byte of a state a pause reads, as it paints the stack, under the same
/// two paints, so a byte the program never wrote reads apart in the two runs and holds no value.
/// </summary>
public static class StackInspector
{
    /// <summary>The crt's label on the instruction in `_start` that calls `ck_entry`, on the committed stack.</summary>
    public const string EnterSymbol = "ck_enter";

    /// <summary>The phase a test's clock records an inspection as, beside the compile's own phases.</summary>
    public const string Phase = "inspected run";

    private const string Shell = "/bin/sh";
    private const string StartOnALine = "cd \"$1\" && read -r start && exec \"$0\"";
    private const string WorkingDirectory = "inspected.cwd";
    private const string Discard = "/dev/null";
    private const string ErrorsFile = "inspected.stderr";
    private const byte FirstPaint = 0xA5;
    private const byte SecondPaint = 0x5A;
    private const int PaintBytes = 1 << 20;

    /// <summary>The bytes Linux's pipe holds before a write waits for a read: the start line and the input together fit them.</summary>
    private const int PipeBytes = 1 << 16;
    private const int ExitedMask = 0x7F;
    private const int StoppedMark = 0x7F;
    private const int ExecuteBreakpointOnFirstRegister = 1;
    private const int ControlRegister = 7;
    private const int SignalStatusBase = 128;
    private const byte Breakpoint = 0xCC;
    private const string EntryWord = "entry";

    /// <summary>
    /// Where a pause stops: once a function's frame is entered, where a return of it begins, or when the process
    /// exits, whatever its function, with its memory whole.
    /// </summary>
    public enum Point
    {
        Entry,
        Return,
        Exit,
    }

    /// <summary>
    /// A pause a compiler test asks for: the first time the program reaches <see cref="At"/> of the function labelled
    /// <see cref="Function"/>, at entry the first call that enters and at return the first call that returns, or the
    /// exit of the process, which names no function. It reads the function's frame, or, when <see cref="State"/> names
    /// a state, that state's static object; at exit it reads a state, the last the run wrote, however it ended.
    /// </summary>
    public sealed record Pause
    {
        private Pause(string? function, Point at, string? state)
        {
            Function = function;
            At = at;
            State = state;
        }

        /// <summary>The label of the function the pause stops in; null exactly at <see cref="Point.Exit"/>.</summary>
        public string? Function { get; }

        public Point At { get; }

        /// <summary>The state the pause reads; null when it reads the function's frame.</summary>
        public string? State { get; }

        /// <summary>The pause at <paramref name="point"/>, `entry` or else `return`, of the function labelled <paramref name="function"/>.</summary>
        public static Pause Of(string point, string function, string? state = null) =>
            new(function, point == EntryWord ? Point.Entry : Point.Return, state);

        /// <summary>The pause that reads <paramref name="state"/> when the process exits.</summary>
        public static Pause Exiting(string state) => new(null, Point.Exit, state);

        /// <summary>Where the pause stops, as a line spells it: `fn main` at return, or exit.</summary>
        public string Spelled => Function is null ? "exit" : $"`fn {Function}` at {At.ToString().ToLowerInvariant()}";
    }

    /// <summary>
    /// The bytes of a frame at one pause, from its base, %rsp there, or of a state, from its address, as each of the two
    /// runs read them. A byte both runs read alike is the program's; one they read apart holds the paint, a byte the program never wrote.
    /// </summary>
    public sealed record Reading(byte[] First, byte[] Second)
    {
        /// <summary>The <paramref name="length"/> bytes at <paramref name="offset"/>, or null when either run did not read them or the runs read one apart.</summary>
        public byte[]? Bytes(long offset, int length) =>
            offset >= 0 && offset + length <= First.Length && First.AsSpan((int)offset, length).SequenceEqual(Second.AsSpan((int)offset, length))
                ? First.AsSpan((int)offset, length).ToArray()
                : null;
    }

    /// <summary>
    /// What one inspected program did: the status it exited with, 128 and the signal's number for a fatal signal as a
    /// shell spells it; what it wrote on stderr; the deepest stack it touched, null when it never reached `ck_enter`; the
    /// stack the binary reserves, its `ck_stack_bytes`; the binary's frame table and its table of states; the bytes each pause
    /// read, by its pause, which holds none for a pause the run never reached; and the 8 bytes of the word the function whose result
    /// the run reads returned the first time it returned, null when the run never returned from it.
    /// </summary>
    public sealed record Inspection(int Status, string Errors, long? Deepest, long Reserved, IReadOnlyList<BinaryFrames.Function> Frames,
        IReadOnlyList<BinaryStates.State> States, IReadOnlyDictionary<Pause, Reading> Paused, Reading? Returned)
    {
        /// <summary>Why the run read nothing at <paramref name="pause"/> for <paramref name="line"/>: it never reaches it.</summary>
        public static string Unreached(Pause pause, string line) => $"the run never reaches {pause.Spelled}, so it reads nothing for `{line}`";
    }

    /// <summary>One run under one paint: its status, what it wrote on stderr, the depth it touched and the bytes each stop read, null for one it never reached.</summary>
    private sealed record Run(int Status, string Errors, long? Deepest, IReadOnlyList<byte[]?> Read);

    /// <summary>
    /// Where the run stops, and what it reads there: the addresses of its code points, and the bytes it reads from the
    /// program's memory and the registers it stopped with.
    /// </summary>
    private sealed record Stop(IReadOnlyList<long> Addresses, Func<SafeFileHandle, long[], byte[]> Read, bool AtExit = false);

    /// <summary>
    /// Runs <paramref name="binary"/> twice under the inspector, each time with <paramref name="input"/> on its
    /// standard input, with what it writes on stderr in a file of <paramref name="scratch"/>, pausing at each of
    /// <paramref name="pauses"/> whose function the binary's table holds, and reading the word the function labelled
    /// <paramref name="returns"/> returns, when the table holds it. Throws an <see cref="IOException"/> that says why
    /// when the binary cannot be inspected or the two runs answer differently.
    /// </summary>
    public static Inspection Inspect(string binary, string scratch, IReadOnlyList<Pause> pauses, string? returns, byte[] input)
    {
        if (input.Length >= PipeBytes)
        {
            throw new IOException(string.Create(CultureInfo.InvariantCulture,
                $"the inspector gives a program at most {PipeBytes - 1} bytes on its standard input, which the pipe holds with the line that starts it, and the test gives {input.Length}"));
        }

        if (Environment.ProcessId == 1)
        {
            throw new IOException("the inspector cannot trace from process 1: .NET reaps every child of process 1, the traced program's stops among them");
        }

        binary = Resolved(binary);
        var elf = ElfFile.Read(binary);
        if (!elf.FixedAddresses)
        {
            throw new IOException($"the inspector measures only a binary linked to fixed addresses, and {binary} is not");
        }

        var enter = elf.Find(EnterSymbol) ?? throw new IOException($"{binary} defines no {EnterSymbol}, the crt's label where _start calls ck_entry");
        var reserved = elf.Find(X86Names.StackBytesSymbol) ?? throw new IOException($"{binary} defines no {X86Names.StackBytesSymbol}");
        var errors = Path.Combine(scratch, ErrorsFile);
        var frames = BinaryFrames.Read(elf);
        var states = BinaryStates.Read(elf);
        IReadOnlyList<Stop?> stops =
        [
            .. pauses.Select(pause => Stopped(pause, frames, states)),
            frames.FirstOrDefault(frame => frame.Label == returns) is { } returning
                ? new Stop(returning.Returns, (_, registers) => BitConverter.GetBytes(registers[Libc.Rax]))
                : null,
        ];
        var unwritten = Unwritten(pauses, states);
        var working = Path.Combine(scratch, WorkingDirectory);
        var first = Traced(binary, working, (long)enter.Value, FirstPaint, errors, stops, unwritten, input);
        var second = Traced(binary, working, (long)enter.Value, SecondPaint, errors, stops, unwritten, input);
        if (first.Status != second.Status || first.Errors != second.Errors || first.Deepest.HasValue != second.Deepest.HasValue
            || !first.Read.Select(read => read is null).SequenceEqual(second.Read.Select(read => read is null)))
        {
            throw new IOException(string.Create(CultureInfo.InvariantCulture,
                $"the program ran two ways under two paints of its stack, exit {first.Status} and exit {second.Status}: it reads a stack byte it never wrote"));
        }

        var paused = pauses.Select((pause, index) => (pause, First: first.Read[index], Second: second.Read[index]))
            .Where(each => each.First is not null)
            .ToDictionary(each => each.pause, each => new Reading(each.First!, each.Second!));
        var returned = first.Read[^1] is { } word ? new Reading(word, second.Read[^1]!) : null;
        return new Inspection(first.Status, first.Errors, first.Deepest is { } deepest ? Math.Max(deepest, second.Deepest!.Value) : null,
            (long)reserved.Value, frames, states, paused, returned);
    }

    /// <summary>
    /// Where <paramref name="pause"/> stops and what it reads there: its function's frame from %rsp, or, when it names a
    /// state, that state's bytes; null when the binary's tables hold no such function or state.
    /// </summary>
    private static Stop? Stopped(Pause pause, IReadOnlyList<BinaryFrames.Function> frames, IReadOnlyList<BinaryStates.State> states)
    {
        var state = states.FirstOrDefault(each => each.Name == pause.State);
        if (pause.At == Point.Exit)
        {
            if (state is null)
            {
                return null;
            }

            return new Stop([], (memory, _) => Bytes(memory, state.Address, state.Bytes), AtExit: true);
        }

        var frame = frames.FirstOrDefault(each => each.Label == pause.Function);
        if (frame is null)
        {
            return null;
        }

        var addresses = pause.At == Point.Entry ? [frame.Entry] : frame.Returns;
        if (pause.State is null)
        {
            return new Stop(addresses, (memory, registers) => Bytes(memory, registers[Libc.Rsp], frame.Extent));
        }

        if (state is null)
        {
            return null;
        }

        return new Stop(addresses, (memory, _) => Bytes(memory, state.Address, state.Bytes));
    }

    /// <summary>
    /// The byte runs, as an address and its bytes, of each state a pause of <paramref name="pauses"/> reads that the
    /// program holds as it starts no value of: the run paints them at `ck_enter` as it paints the stack, so a byte of a
    /// state that is still paint when the pause reads it is a byte the program never wrote.
    /// </summary>
    private static IReadOnlyList<(long Address, long Bytes)> Unwritten(IReadOnlyList<Pause> pauses, IReadOnlyList<BinaryStates.State> states)
    {
        var unwritten = new List<(long Address, long Bytes)>();
        foreach (var state in states)
        {
            if (!pauses.Any(pause => pause.State == state.Name))
            {
                continue;
            }

            foreach (var (offset, bytes) in state.Unwritten)
            {
                unwritten.Add((state.Address + offset, bytes));
            }
        }

        return unwritten;
    }

    /// <summary>
    /// One run of <paramref name="binary"/> traced, its stack and the <paramref name="unwritten"/> bytes of its states
    /// painted with <paramref name="paint"/> at <paramref name="enter"/>, paused at each of <paramref name="stops"/> but
    /// those that are null, with <paramref name="input"/> on its standard input. The run works in
    /// <paramref name="working"/>, a directory made fresh and empty for it alone and removed with all it holds once the
    /// run ends, so a relative path the program names lies inside it and no run sees what another left.
    /// </summary>
    private static Run Traced(string binary, string working, long enter, byte paint, string errors, IReadOnlyList<Stop?> stops,
        IReadOnlyList<(long Address, long Bytes)> unwritten, byte[] input)
    {
        Emptied(working);
        var pid = Spawned(binary, working, errors, out var start);
        var reaped = false;
        try
        {
            Checked(Libc.Ptrace(Libc.PtraceSeize, pid, 0, Libc.PtraceOptionTraceExec | Libc.PtraceOptionTraceExit | Libc.PtraceOptionExitKill),
                "seize the program");
            byte[] started = [(byte)'\n', .. input];
            var written = Libc.Write(start, started, started.Length);
            Checked(written, "start the program");
            if (written != started.Length)
            {
                throw new IOException(string.Create(CultureInfo.InvariantCulture,
                    $"the inspector gave the program {written} of the {started.Length} bytes that start it and make its input"));
            }

            Libc.Close(start);
            start = -1;
            var execed = false;
            (long Bottom, long Top)? painted = null;
            long? deepest = null;
            long overrun = 0;
            var read = new byte[]?[stops.Count];
            Dictionary<long, byte> armed = [];
            while (true)
            {
                var status = Waited(pid);
                if ((status & ExitedMask) == 0)
                {
                    reaped = true;
                    return execed ? new Run((status >> 8) & 0xFF, File.ReadAllText(errors), deepest, read)
                        : throw new IOException($"{binary} did not start: {File.ReadAllText(errors).Trim()}");
                }

                if ((status & 0xFF) != StoppedMark)
                {
                    reaped = true;
                    return new Run(SignalStatusBase + (status & ExitedMask), File.ReadAllText(errors), deepest, read);
                }

                var signal = (status >> 8) & 0xFF;
                var deliver = 0;
                switch (status >> 16)
                {
                    case Libc.PtraceEventExec when new FileInfo($"/proc/{pid}/exe").LinkTarget == binary:
                        execed = true;
                        Poke(pid, Libc.DebugRegisters, enter);
                        Poke(pid, Libc.DebugRegisters + (ControlRegister * sizeof(long)), ExecuteBreakpointOnFirstRegister);
                        armed = Armed(pid, stops);
                        break;
                    case Libc.PtraceEventExit:
                        Exiting(pid, stops, read);
                        deepest = painted is { } stack ? Math.Max(Measured(pid, stack.Bottom, stack.Top, paint), overrun) : null;
                        break;
                    case 0 when signal == Libc.Trap && execed && painted is null && Registers(pid) is var registers && registers[Libc.Rip] == enter:
                        painted = (Painted(pid, registers[Libc.Rsp], paint), registers[Libc.Rsp]);
                        PaintedStates(pid, unwritten, paint);
                        Poke(pid, Libc.DebugRegisters + (ControlRegister * sizeof(long)), 0);
                        break;
                    case 0 when signal == Libc.Trap && Registers(pid) is var stopped && armed.ContainsKey(stopped[Libc.Rip] - 1):
                        Paused(pid, stopped, stops, read, armed);
                        break;
                    case 0 when signal == Libc.SegmentationFault && painted is { } faulted:
                        overrun = Math.Max(overrun, Overrun(pid, faulted.Bottom, faulted.Top));
                        deliver = signal;
                        break;
                    case 0:
                        deliver = signal;
                        break;
                    default:
                        break;
                }

                Checked(Libc.Ptrace(Libc.PtraceCont, pid, 0, deliver), "continue the program");
            }
        }
        finally
        {
            if (start >= 0)
            {
                Libc.Close(start);
            }

            if (!reaped)
            {
                Libc.SendSignal(pid, Libc.Kill);
                while (Libc.WaitPid(pid, out _, Libc.WaitAll) < 0 && Marshal.GetLastPInvokeError() == Libc.Interrupted)
                {
                }
            }

            Directory.Delete(working, recursive: true);
        }
    }

    /// <summary><paramref name="directory"/> made, and empty: a directory a run before left there is removed first with all it holds.</summary>
    private static void Emptied(string directory)
    {
        if (Directory.Exists(directory))
        {
            Directory.Delete(directory, recursive: true);
        }

        Directory.CreateDirectory(directory);
    }

    /// <summary>A breakpoint at each address of every stop, written into the process's code; answers the byte each one took the place of, by its address.</summary>
    private static Dictionary<long, byte> Armed(int pid, IReadOnlyList<Stop?> stops)
    {
        var armed = new Dictionary<long, byte>();
        using var memory = Memory(pid);
        var code = new byte[1];
        foreach (var address in stops.OfType<Stop>().SelectMany(stop => stop.Addresses).Distinct())
        {
            Whole(RandomAccess.Read(memory, code, address), code.Length, address, "read the code");
            armed[address] = code[0];
            RandomAccess.Write(memory, [Breakpoint], address);
        }

        return armed;
    }

    /// <summary>
    /// The program stopped just past the breakpoint at the address before %rip in <paramref name="registers"/>: each stop
    /// there reads what it reads, every breakpoint no stop still waits for takes its own byte back, and the program
    /// goes on at the instruction the breakpoint stood on.
    /// </summary>
    private static void Paused(int pid, long[] registers, IReadOnlyList<Stop?> stops, byte[]?[] read, Dictionary<long, byte> armed)
    {
        var address = registers[Libc.Rip] - 1;
        using var memory = Memory(pid);
        for (var index = 0; index < stops.Count; index++)
        {
            if (stops[index] is { } stop && read[index] is null && stop.Addresses.Contains(address))
            {
                read[index] = stop.Read(memory, registers);
            }
        }

        var waited = stops.Select((stop, index) => (stop, index)).Where(each => each.stop is not null && read[each.index] is null)
            .SelectMany(each => each.stop!.Addresses).ToHashSet();
        foreach (var (at, code) in armed.Where(each => !waited.Contains(each.Key)).ToList())
        {
            RandomAccess.Write(memory, [code], at);
            armed.Remove(at);
        }

        registers[Libc.Rip] = address;
        Checked(Libc.PtraceGiving(Libc.PtraceSetRegs, pid, 0, registers), "set the program's registers");
    }

    /// <summary>The <paramref name="length"/> bytes of the program's memory from <paramref name="address"/>: a frame from its base, %rsp, or a state.</summary>
    private static byte[] Bytes(SafeFileHandle memory, long address, long length)
    {
        var bytes = new byte[length];
        Whole(RandomAccess.Read(memory, bytes, address), bytes.Length, address, "read the memory");
        return bytes;
    }

    /// <summary>Throws unless <paramref name="count"/>, the bytes a read at <paramref name="address"/> answered, is the <paramref name="wanted"/> it asked for.</summary>
    private static void Whole(int count, int wanted, long address, string what)
    {
        if (count != wanted)
        {
            throw new IOException(string.Create(CultureInfo.InvariantCulture, $"the inspector could not {what} of the program at 0x{address:x}"));
        }
    }

    /// <summary>
    /// The process of `/bin/sh` that moves into <paramref name="working"/> and execs <paramref name="binary"/> there once a
    /// line arrives on its stdin, through the write end of a pipe given in <paramref name="start"/>; its stdout is dropped
    /// and its stderr goes to <paramref name="errors"/>.
    /// </summary>
    private static int Spawned(string binary, string working, string errors, out int start)
    {
        var ends = new int[2];
        Checked(Libc.Pipe(ends, Libc.CloseOnExec), "make the pipe that starts the program");
        start = ends[1];
        var actions = Marshal.AllocHGlobal(Libc.FileActionsBytes);
        string[] words = [Shell, "-c", StartOnALine, binary, working];
        var arguments = words.Select(Marshal.StringToCoTaskMemUTF8).Append(0).ToArray();
        try
        {
            Spawning(Libc.FileActionsInit(actions));
            Spawning(Libc.FileActionsDup(actions, ends[0], 0));
            Spawning(Libc.FileActionsOpen(actions, 1, Discard, Libc.WriteOnly, 0));
            Spawning(Libc.FileActionsOpen(actions, 2, errors, Libc.WriteOnly | Libc.Create | Libc.Truncate, Libc.OwnerReadWrite));
            Spawning(Libc.PosixSpawn(out var pid, Shell, actions, 0, arguments, [0]));
            return pid;
        }
        catch (IOException)
        {
            Libc.Close(start);
            throw;
        }
        finally
        {
            Libc.FileActionsDestroy(actions);
            Marshal.FreeHGlobal(actions);
            foreach (var argument in arguments)
            {
                Marshal.FreeCoTaskMem(argument);
            }

            Libc.Close(ends[0]);
        }
    }

    /// <summary>
    /// Paints every byte of the stack's mapping below <paramref name="top"/>, the %rsp at `ck_enter`, with
    /// <paramref name="paint"/>, and answers the mapping's lowest byte.
    /// </summary>
    private static long Painted(int pid, long top, byte paint)
    {
        var bottom = MappingBelow(pid, top);
        var bytes = new byte[PaintBytes];
        Array.Fill(bytes, paint);
        using var memory = Memory(pid);
        for (var at = bottom; at < top; at += PaintBytes)
        {
            RandomAccess.Write(memory, bytes.AsSpan(0, (int)Math.Min(PaintBytes, top - at)), at);
        }

        return bottom;
    }

    /// <summary>The program exits with its memory whole: each stop that waits for the exit, a pause at exit, reads what it reads.</summary>
    private static void Exiting(int pid, IReadOnlyList<Stop?> stops, byte[]?[] read)
    {
        var registers = Registers(pid);
        using var memory = Memory(pid);
        for (var index = 0; index < stops.Count; index++)
        {
            if (stops[index] is { AtExit: true } stop && read[index] is null)
            {
                read[index] = stop.Read(memory, registers);
            }
        }
    }

    /// <summary>Paints each byte run of <paramref name="unwritten"/>, the bytes of states the program holds no value of as it starts, with <paramref name="paint"/>.</summary>
    private static void PaintedStates(int pid, IReadOnlyList<(long Address, long Bytes)> unwritten, byte paint)
    {
        using var memory = Memory(pid);
        foreach (var (address, bytes) in unwritten)
        {
            var painting = new byte[bytes];
            Array.Fill(painting, paint);
            RandomAccess.Write(memory, painting, address);
        }
    }

    /// <summary>The bytes from <paramref name="top"/> down to the lowest byte between it and <paramref name="bottom"/> that no longer holds <paramref name="paint"/>.</summary>
    private static long Measured(int pid, long bottom, long top, byte paint)
    {
        var bytes = new byte[PaintBytes];
        using var memory = Memory(pid);
        for (var at = bottom; at < top; at += PaintBytes)
        {
            var span = bytes.AsSpan(0, (int)Math.Min(PaintBytes, top - at));
            if (RandomAccess.Read(memory, span, at) != span.Length)
            {
                throw new IOException(string.Create(CultureInfo.InvariantCulture, $"could not read the program's stack at 0x{at:x}"));
            }

            if (span.IndexOfAnyExcept(paint) is var changed and >= 0)
            {
                return top - (at + changed);
            }
        }

        return 0;
    }

    /// <summary>
    /// The bytes from <paramref name="top"/> down to the address a fault stopped the program at, when the fault is the
    /// stack running past its mapping: the address lies below the mapping's lowest byte, <paramref name="bottom"/>, and no
    /// more than a word below %rsp, where a push, a call or a write into the frame just reserved reaches. Any other fault
    /// is not the stack's, and answers 0.
    /// </summary>
    private static long Overrun(int pid, long bottom, long top)
    {
        var signal = new long[Libc.SignalInfoWords];
        Checked(Libc.Ptrace(Libc.PtraceGetSignalInfo, pid, 0, signal), "read the program's fault");
        var address = signal[Libc.FaultAddress];
        return address < bottom && address >= Registers(pid)[Libc.Rsp] - sizeof(long) ? top - address : 0;
    }

    /// <summary>The lowest byte of the mapping that holds the byte just below <paramref name="top"/>, as /proc/pid/maps lists it.</summary>
    private static long MappingBelow(int pid, long top)
    {
        foreach (var line in File.ReadLines($"/proc/{pid}/maps"))
        {
            var range = line[..line.IndexOf(' ', StringComparison.Ordinal)].Split('-');
            var low = long.Parse(range[0], NumberStyles.HexNumber, CultureInfo.InvariantCulture);
            var high = long.Parse(range[1], NumberStyles.HexNumber, CultureInfo.InvariantCulture);
            if (low < top && top <= high)
            {
                return low;
            }
        }

        throw new IOException(string.Create(CultureInfo.InvariantCulture, $"no mapping of the program holds its stack below 0x{top:x}"));
    }

    /// <summary>
    /// <paramref name="path"/> with every symlink resolved, as the kernel spells the image of a process in
    /// /proc/pid/exe, so the exec of the binary is known by its path.
    /// </summary>
    private static string Resolved(string path)
    {
        var resolved = Libc.RealPath(path, 0);
        Checked(resolved == 0 ? -1 : 0, $"resolve {path}");
        try
        {
            return Marshal.PtrToStringUTF8(resolved)!;
        }
        finally
        {
            Libc.Free(resolved);
        }
    }

    private static SafeFileHandle Memory(int pid) =>
        File.OpenHandle($"/proc/{pid}/mem", FileMode.Open, FileAccess.ReadWrite, FileShare.ReadWrite);

    private static long[] Registers(int pid)
    {
        var registers = new long[Libc.RegisterWords];
        Checked(Libc.Ptrace(Libc.PtraceGetRegs, pid, 0, registers), "read the program's registers");
        return registers;
    }

    private static void Poke(int pid, int offset, long value) =>
        Checked(Libc.Ptrace(Libc.PtracePokeUser, pid, offset, (nint)value), "set a debug register of the program");

    /// <summary>The next wait status of <paramref name="pid"/>, waited for again when a signal interrupts the wait.</summary>
    private static int Waited(int pid)
    {
        while (true)
        {
            if (Libc.WaitPid(pid, out var status, Libc.WaitAll) >= 0)
            {
                return status;
            }

            if (Marshal.GetLastPInvokeError() != Libc.Interrupted)
            {
                Checked(-1, "wait for the program");
            }
        }
    }

    private static void Checked(long result, string what)
    {
        if (result < 0)
        {
            throw new IOException($"the inspector could not {what}: {Marshal.GetLastPInvokeErrorMessage()}");
        }
    }

    private static void Spawning(int error)
    {
        if (error != 0)
        {
            throw new IOException($"the inspector could not start {Shell}: {Marshal.GetPInvokeErrorMessage(error)}");
        }
    }
}
