using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The <see cref="Term"/> of each value of one function that it computes from its parameters alone. A parameter the
/// function never writes holds the value it arrived with, and so does each field of a value a parameter passes by its
/// address when nothing writes through that address: a call that lends a place may write through each address it
/// passes. A local written by assignments of uses or leaves over such values
/// holds what the one that ran last computed, wherever it is read: the value of the one assignment when there is one,
/// and one of their values, a <see cref="Term.Choice"/>, when there are more. A call's result holds what its callee's
/// result term computes over what the call passes, once <see cref="Returned"/> gives it. A field of a record a local
/// holds in its own bytes, which the function puts a value at once and writes in no other way, holds that value. Any
/// other value, a call's result its callee gives no term of, a value that reads itself or a field written more than
/// once, has no term. A term is read at a point, where the facts that bound each of its parts hold. A value written
/// before that point read each local as it was where it was written, so it reads a local only where no write of that
/// local can lie between its own write and the point, as <see cref="Paths"/> says, and has no term otherwise.
/// </summary>
public sealed class Terms
{
    private readonly Dictionary<MirLocal, int> _parameters = [];
    private readonly Dictionary<MirLocal, List<Write>> _written = [];
    private readonly Dictionary<MirCall, Term> _returned = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<MirLocal, List<Put>> _puts = [];
    private readonly HashSet<MirLocal> _spoiled = [];
    private readonly Paths _paths;

    /// <summary>One write of a word local at <see cref="At"/>: an assignment of <see cref="Value"/>, or the result of <see cref="Call"/>.</summary>
    private sealed record Write(MirRvalue? Value, MirCall? Call, ProgramPoint At);

    /// <summary>A value <see cref="Statement"/> puts at a field, at <see cref="At"/>.</summary>
    private sealed record Put(MirPut Statement, ProgramPoint At);

    /// <summary>
    /// One read of a term: <see cref="Facts"/>, the facts at <see cref="At"/>, the point the term is read at, and
    /// <see cref="Written"/>, where the value being read was written, or null for a value read at that point itself;
    /// <see cref="Locals"/>, the locals whose writes the read is inside, so a value that reads itself has no term.
    /// </summary>
    private sealed record Reading(Facts Facts, ProgramPoint At, ProgramPoint? Written, HashSet<MirLocal> Locals)
    {
        /// <summary>The same read, inside a value written at <paramref name="written"/>.</summary>
        public Reading Inside(ProgramPoint written) => this with { Written = written };
    }

    /// <summary>
    /// The terms of <paramref name="function"/>'s values: what each local is written with and where, and how the bytes
    /// each local holds or points at are written.
    /// </summary>
    public Terms(MirFunction function)
    {
        _paths = new Paths(function);
        for (var index = 0; index < function.Parameters.Count; index++)
        {
            _parameters[function.Parameters[index]] = index;
        }

        for (var index = 0; index < function.Blocks.Count; index++)
        {
            var block = function.Blocks[index];
            for (var at = 0; at < block.Statements.Count; at++)
            {
                if (block.Statements[at] is MirAssign assign)
                {
                    Wrote(assign.Target, new Write(assign.Value, null, new(index, at)));
                }
            }

            if (block.Terminator.Written is { } destination)
            {
                Wrote(destination, new Write(null, block.Terminator as MirCall, new(index, block.Statements.Count)));
            }
        }

        for (var index = 0; index < function.Blocks.Count; index++)
        {
            var block = function.Blocks[index];
            for (var at = 0; at < block.Statements.Count; at++)
            {
                Stored(block.Statements[at], new(index, at));
            }

            if (block.Terminator is MirCall { Destination: null, Arguments: [MirRead first, ..] })
            {
                Spoiled(first.Local);
            }

            if (block.Terminator is MirCall { Lends: true } lending)
            {
                foreach (var argument in lending.Arguments.OfType<MirRead>())
                {
                    Spoiled(argument.Local);
                }
            }
        }
    }

    /// <summary>Whether <paramref name="parameter"/> holds the value it arrived with wherever it is read: the function never writes it.</summary>
    public bool Arrived(MirLocal parameter) => !_written.ContainsKey(parameter);

    /// <summary>The place whose address <paramref name="local"/> holds when the one assignment of it takes one, or null.</summary>
    public MirPlace? Pointed(MirLocal local)
    {
        if (Single(local) is MirAddress address)
        {
            return address.Of;
        }

        return null;
    }

    /// <summary>What the one write of <paramref name="local"/> assigns, when an assignment is its one write; null otherwise.</summary>
    public MirRvalue? Single(MirLocal local)
    {
        if (_written.TryGetValue(local, out var writes) && writes is [{ Value: { } value }])
        {
            return value;
        }

        return null;
    }

    /// <summary>
    /// The result of <paramref name="call"/> holds <paramref name="result"/>, its callee's result term at the call, over
    /// this function's parameters, or has no term when it is null.
    /// </summary>
    public void Returned(MirCall call, Term? result)
    {
        if (result is null)
        {
            return;
        }

        _returned[call] = result;
    }

    /// <summary>
    /// The term of the value <paramref name="check"/>, at <paramref name="at"/>, claims of, each part bound by what
    /// <paramref name="facts"/>, the facts before it, know of it; null for a statement that checks no claim, a claim
    /// answered as a value, which puts none on a caller, a count the compiler keeps, and a value with no term.
    /// </summary>
    public Term? Claimed(MirStatement check, Facts facts, ProgramPoint at)
    {
        if (!Claims(check))
        {
            return null;
        }

        var reading = new Reading(facts, at, null, []);
        if (check is MirCheckBound bound)
        {
            return Of(bound.Slot.Index, reading);
        }

        if (check is MirCheckFits fits)
        {
            return Of(fits.Value, reading);
        }

        return Computed(((MirAssign)check).Value, reading);
    }

    /// <summary>
    /// Whether <paramref name="check"/> claims something a caller may prove: a check of a slot, or a claim answered by
    /// no value and kept for no count.
    /// </summary>
    public static bool Claims(MirStatement check)
    {
        if (check is MirCheckBound)
        {
            return true;
        }

        return MirExits.Claim(check) is { Answers: null, Count: false };
    }

    /// <summary>
    /// The term of <paramref name="operand"/> read at <paramref name="at"/>, each part bound by what
    /// <paramref name="facts"/>, the facts there, know of it; null when it has none.
    /// </summary>
    public Term? Of(MirOperand operand, Facts facts, ProgramPoint at) => Of(operand, new Reading(facts, at, null, []));

    /// <summary>
    /// The term of the scalar at <paramref name="place"/> read at <paramref name="at"/>, bound by what
    /// <paramref name="facts"/>, the facts there, know of it; null when it has none.
    /// </summary>
    public Term? Of(MirPlace place, Facts facts, ProgramPoint at) => Of(place, new Reading(facts, at, null, []));

    private Term? Of(MirOperand operand, Reading reading)
    {
        var facts = reading.Facts;
        if (operand is MirConstant constant)
        {
            return new Term.Constant(constant.Value, facts.Of(constant));
        }

        if (operand is MirLoaded loaded)
        {
            return Of(loaded.Place, reading);
        }

        if (operand is not MirRead read)
        {
            return null;
        }

        var known = facts.Of(read.Local);
        if (_parameters.TryGetValue(read.Local, out var index))
        {
            if (_written.ContainsKey(read.Local))
            {
                return null;
            }

            return new Term.Parameter(index, known);
        }

        if (!_written.TryGetValue(read.Local, out var writes))
        {
            return null;
        }

        if (Stale(reading, writes.Select(write => write.At)))
        {
            return null;
        }

        if (!reading.Locals.Add(read.Local))
        {
            return null;
        }

        var choices = Choices(writes, reading);
        reading.Locals.Remove(read.Local);
        if (choices is null)
        {
            return null;
        }

        if (choices is [var one])
        {
            return new Term.Narrowed(one, known);
        }

        return new Term.Narrowed(new Term.Choice(choices), known);
    }

    /// <summary>
    /// Whether the value <paramref name="reading"/> is inside was written where it read what one of
    /// <paramref name="writes"/> may change before the point the term is read at: the facts there are then no facts of
    /// what it read. A value read at that point itself reads what holds there.
    /// </summary>
    private bool Stale(Reading reading, IEnumerable<ProgramPoint> writes)
    {
        if (reading.Written is not { } written)
        {
            return false;
        }

        return _paths.Between(written, writes, reading.At);
    }

    /// <summary>The term of what each of <paramref name="writes"/> writes, or null when one of them has none.</summary>
    private List<Term>? Choices(List<Write> writes, Reading reading)
    {
        var choices = new List<Term>();
        foreach (var write in writes)
        {
            Term? written = null;
            if (write.Call is { } call)
            {
                written = _returned.GetValueOrDefault(call);
            }
            else if (write.Value is { } value)
            {
                written = Computed(value, reading.Inside(write.At));
            }

            if (written is null)
            {
                return null;
            }

            choices.Add(written);
        }

        return choices;
    }

    /// <summary>
    /// The term of the scalar at <paramref name="place"/>: a field of the value a parameter passes by its address when
    /// nothing writes through it, or the one value the function puts at a field a local holds in its own bytes and
    /// writes in no other way; null for any other place.
    /// </summary>
    private Term? Of(MirPlace place, Reading reading)
    {
        var through = place.Steps is [MirDeref, ..];
        if (through && Pointed(place.Local) is { } at)
        {
            return Of(new MirPlace(at.Local, place.Type, [.. at.Steps, .. place.Steps.Skip(1)]), reading);
        }

        if (_spoiled.Contains(place.Local))
        {
            return null;
        }

        if (through)
        {
            return Field(place, reading.Facts);
        }

        if (FieldAt.Of(place) is not { } field || !_puts.TryGetValue(place.Local, out var puts))
        {
            return null;
        }

        var overlapping = puts.Where(put => FieldAt.Of(put.Statement.Target) is { } target && target.Overlaps(field)).ToList();
        if (overlapping is not [var only] || FieldAt.Of(only.Statement.Target) != field)
        {
            return null;
        }

        if (Stale(reading, [only.At]))
        {
            return null;
        }

        if (!reading.Locals.Add(place.Local))
        {
            return null;
        }

        var value = Of(only.Statement.Value, reading.Inside(only.At));
        reading.Locals.Remove(place.Local);
        if (value is null)
        {
            return null;
        }

        return new Term.Narrowed(value, reading.Facts.Place(place));
    }

    /// <summary>
    /// The term of the scalar at <paramref name="place"/>, reached through the address its local holds and then by
    /// fields alone: a field of the value a parameter the function never writes passes; null for any other.
    /// </summary>
    private Term? Field(MirPlace place, Facts facts)
    {
        var fields = place.Steps.Skip(1).ToList();
        if (fields.Count == 0 || fields.Any(step => step is not MirField))
        {
            return null;
        }

        if (!_parameters.TryGetValue(place.Local, out var index) || _written.ContainsKey(place.Local))
        {
            return null;
        }

        return new Term.Field(index, place, facts.Place(place));
    }

    /// <summary>
    /// The term of what <paramref name="value"/> computes, or null when it has none. A leaf's operands take the place
    /// of its own, and a load reads its place.
    /// </summary>
    private Term? Computed(MirRvalue value, Reading reading)
    {
        if (value is MirUse use)
        {
            return Of(use.Operand, reading);
        }

        if (value is MirLoad load)
        {
            return Of(load.Source, reading);
        }

        if (value is not MirLeaf leaf)
        {
            return null;
        }

        var operands = new List<Term>();
        foreach (var argument in leaf.Arguments)
        {
            if (Of(argument, reading) is not { } operand)
            {
                return null;
            }

            operands.Add(operand);
        }

        return new Term.Leaf(leaf, operands);
    }

    /// <summary><paramref name="local"/> written by <paramref name="write"/>.</summary>
    private void Wrote(MirLocal local, Write write)
    {
        if (!_written.TryGetValue(local, out var writes))
        {
            writes = [];
            _written[local] = writes;
        }

        writes.Add(write);
    }

    /// <summary>The bytes <paramref name="statement"/>, at <paramref name="at"/>, writes, as <see cref="Stored(MirPlace, Put?)"/> keeps them.</summary>
    private void Stored(MirStatement statement, ProgramPoint at)
    {
        if (statement is MirPut put)
        {
            Stored(put.Target, new Put(put, at));
        }
        else if (statement is MirCopy copy)
        {
            Stored(copy.To, null);
        }
        else if (statement is MirZero zero)
        {
            Stored(zero.List, null);
        }
        else if (statement is MirMark mark)
        {
            Stored(mark.List, null);
        }
        else if (statement is MirOccupy occupy)
        {
            Stored(occupy.List, null);
        }
    }

    /// <summary>
    /// The bytes at <paramref name="place"/> written, by <paramref name="put"/> or in any other way when it is null. A
    /// value put at a field of a local's own bytes is kept, to give that field its term; any other write leaves the
    /// local no field with a term, and a write through an address leaves none to whatever the address may point at, as
    /// <see cref="Spoiled"/> finds it. The only addresses of a frame's own bytes are those its assignments take.
    /// </summary>
    private void Stored(MirPlace place, Put? put)
    {
        if (place.Steps is [MirDeref, ..])
        {
            Spoiled(place.Local);
            return;
        }

        if (put is null || FieldAt.Of(place) is null)
        {
            _spoiled.Add(place.Local);
            return;
        }

        if (!_puts.TryGetValue(place.Local, out var puts))
        {
            puts = [];
            _puts[place.Local] = puts;
        }

        puts.Add(put);
    }

    /// <summary>
    /// The bytes at an address <paramref name="pointer"/> may hold written in a way no term follows: those of each local
    /// whose address an assignment of it, or of a local it copies, takes, and those a parameter points at.
    /// </summary>
    private void Spoiled(MirLocal pointer)
    {
        var pending = new Stack<MirLocal>([pointer]);
        var seen = new HashSet<MirLocal>();
        while (pending.TryPop(out var local))
        {
            if (!seen.Add(local))
            {
                continue;
            }

            if (_parameters.ContainsKey(local))
            {
                _spoiled.Add(local);
            }

            if (!_written.TryGetValue(local, out var writes))
            {
                continue;
            }

            foreach (var write in writes)
            {
                if (write.Value is MirAddress address)
                {
                    Stored(address.Of, null);
                }
                else if (write.Value is MirUse { Operand: MirRead read })
                {
                    pending.Push(read.Local);
                }
            }
        }
    }
}
