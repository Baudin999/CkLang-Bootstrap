using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The <see cref="Term"/> of each value of one function that it computes from its parameters alone. A parameter the
/// function never writes holds the value it arrived with, and so does each field of a value a parameter passes by its
/// address when nothing writes through that address. A local written by assignments of uses or leaves over such values
/// holds what the one that ran last computed, wherever it is read: the value of the one assignment when there is one,
/// and one of their values, a <see cref="Term.Choice"/>, when there are more. A call's result holds what its callee's
/// result term computes over what the call passes, once <see cref="Returned"/> gives it. A field of a record a local
/// holds in its own bytes, which the function puts a value at once and writes in no other way, holds that value. Any
/// other value, a call's result its callee gives no term of, a value that reads itself or a field written more than
/// once, has no term.
/// </summary>
public sealed class Terms
{
    private readonly Dictionary<MirLocal, int> _parameters = [];
    private readonly Dictionary<MirLocal, List<Write>> _written = [];
    private readonly Dictionary<MirCall, Term> _returned = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<MirLocal, List<MirPut>> _puts = [];
    private readonly HashSet<MirLocal> _spoiled = [];

    /// <summary>One write of a word local: an assignment of <see cref="Value"/>, or the result of <see cref="Call"/>.</summary>
    private sealed record Write(MirRvalue? Value, MirCall? Call);

    /// <summary>
    /// The terms of <paramref name="function"/>'s values: what each local is written with, and how the bytes each local
    /// holds or points at are written.
    /// </summary>
    public Terms(MirFunction function)
    {
        for (var index = 0; index < function.Parameters.Count; index++)
        {
            _parameters[function.Parameters[index]] = index;
        }

        foreach (var block in function.Blocks)
        {
            foreach (var statement in block.Statements)
            {
                if (statement is MirAssign assign)
                {
                    Wrote(assign.Target, new Write(assign.Value, null));
                }
            }

            if (block.Terminator is MirCall { Destination: { } destination } call)
            {
                Wrote(destination, new Write(null, call));
            }
        }

        foreach (var block in function.Blocks)
        {
            foreach (var statement in block.Statements)
            {
                Stored(statement);
            }

            if (block.Terminator is MirCall { Destination: null, Arguments: [MirRead first, ..] })
            {
                Spoiled(first.Local);
            }
        }
    }

    /// <summary>Whether <paramref name="parameter"/> holds the value it arrived with wherever it is read: the function never writes it.</summary>
    public bool Arrived(MirLocal parameter) => !_written.ContainsKey(parameter);

    /// <summary>The place whose address <paramref name="local"/> holds when the one assignment of it takes one, or null.</summary>
    public MirPlace? Pointed(MirLocal local)
    {
        if (_written.TryGetValue(local, out var writes) && writes is [{ Value: MirAddress address }])
        {
            return address.Of;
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
    /// The term of the value <paramref name="check"/> claims of, each part bound by what <paramref name="facts"/>, the
    /// facts before it, know of it; null for a statement that checks no claim, a claim answered as a value, which puts
    /// none on a caller, a count the compiler keeps, and a value with no term.
    /// </summary>
    public Term? Claimed(MirStatement check, Facts facts)
    {
        if (check is MirCheckBound bound)
        {
            return Of(bound.Slot.Index, facts);
        }

        if (MirExits.Claim(check) is not { Answers: null, Count: false })
        {
            return null;
        }

        if (check is MirCheckFits fits)
        {
            return Of(fits.Value, facts);
        }

        return Computed(((MirAssign)check).Value, facts, []);
    }

    /// <summary>The term of <paramref name="operand"/>, each part bound by what <paramref name="facts"/> know of it; null when it has none.</summary>
    public Term? Of(MirOperand operand, Facts facts) => Of(operand, facts, []);

    /// <summary>The term of the scalar at <paramref name="place"/>, bound by what <paramref name="facts"/> know of it; null when it has none.</summary>
    public Term? Of(MirPlace place, Facts facts) => Of(place, facts, []);

    private Term? Of(MirOperand operand, Facts facts, HashSet<MirLocal> reading)
    {
        if (operand is MirConstant constant)
        {
            return new Term.Constant(constant.Value, facts.Of(constant));
        }

        if (operand is MirLoaded loaded)
        {
            return Of(loaded.Place, facts, reading);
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

        if (!_written.TryGetValue(read.Local, out var values))
        {
            return null;
        }

        if (!reading.Add(read.Local))
        {
            return null;
        }

        var choices = Choices(values, facts, reading);
        reading.Remove(read.Local);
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

    /// <summary>The term of what each of <paramref name="writes"/> writes, or null when one of them has none.</summary>
    private List<Term>? Choices(List<Write> writes, Facts facts, HashSet<MirLocal> reading)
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
                written = Computed(value, facts, reading);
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
    private Term? Of(MirPlace place, Facts facts, HashSet<MirLocal> reading)
    {
        var through = place.Steps is [MirDeref, ..];
        if (through && Pointed(place.Local) is { } at)
        {
            return Of(new MirPlace(at.Local, place.Type, [.. at.Steps, .. place.Steps.Skip(1)]), facts, reading);
        }

        if (_spoiled.Contains(place.Local))
        {
            return null;
        }

        if (through)
        {
            return Field(place, facts);
        }

        if (FieldAt.Of(place) is not { } field || !_puts.TryGetValue(place.Local, out var puts))
        {
            return null;
        }

        var overlapping = puts.Where(put => FieldAt.Of(put.Target) is { } target && target.Overlaps(field)).ToList();
        if (overlapping is not [var only] || FieldAt.Of(only.Target) != field)
        {
            return null;
        }

        if (!reading.Add(place.Local))
        {
            return null;
        }

        var value = Of(only.Value, facts, reading);
        reading.Remove(place.Local);
        if (value is null)
        {
            return null;
        }

        return new Term.Narrowed(value, facts.Place(place));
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
    private Term? Computed(MirRvalue value, Facts facts, HashSet<MirLocal> reading)
    {
        if (value is MirUse use)
        {
            return Of(use.Operand, facts, reading);
        }

        if (value is MirLoad load)
        {
            return Of(load.Source, facts, reading);
        }

        if (value is not MirLeaf leaf)
        {
            return null;
        }

        var operands = new List<Term>();
        foreach (var argument in leaf.Arguments)
        {
            if (Of(argument, facts, reading) is not { } operand)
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

    /// <summary>The bytes each statement that writes bytes writes, as <see cref="Stored(MirPlace, MirPut?)"/> keeps them.</summary>
    private void Stored(MirStatement statement)
    {
        if (statement is MirPut put)
        {
            Stored(put.Target, put);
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
    private void Stored(MirPlace place, MirPut? put)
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

            if (!_written.TryGetValue(local, out var values))
            {
                continue;
            }

            foreach (var write in values)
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
