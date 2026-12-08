using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The locals live where each block of a function starts: those some path from there reads before it writes them
/// whole. A word is written whole by the assignment or the call that writes it. A value stored in bytes is written whole
/// by a copy of a whole value into it, by a call that writes its result there, through the address the block takes of
/// it for that call alone, and by a write of each field of a record one after another, which nothing reads between, as
/// a record literal is built. Any other node that names a local reads it, a write of a part among them, which keeps the
/// rest. A stop goes on at the block it resumes at, so what is live there is live where it stops.
/// </summary>
public sealed class Liveness
{
    private readonly HashSet<MirLocal>[] _in;

    private Liveness(HashSet<MirLocal>[] live) => _in = live;

    /// <summary>The locals live where <paramref name="block"/> starts.</summary>
    public IReadOnlySet<MirLocal> In(MirBlockId block) => _in[block.Index];

    /// <summary>The liveness of <paramref name="function"/>, whose locals <paramref name="types"/> types.</summary>
    public static Liveness Of(MirFunction function, TypeTable types)
    {
        var blocks = function.Blocks;
        var live = blocks.Select(_ => new HashSet<MirLocal>()).ToArray();
        var changed = true;
        while (changed)
        {
            changed = false;
            for (var index = blocks.Count - 1; index >= 0; index--)
            {
                var block = blocks[index];
                var set = new HashSet<MirLocal>();
                foreach (var exit in MirExits.Of(block))
                {
                    set.UnionWith(live[exit.Index]);
                }

                new Walk(function, types, set).Through(block);
                if (!set.SetEquals(live[index]))
                {
                    live[index] = set;
                    changed = true;
                }
            }
        }

        return new Liveness(live);
    }

    /// <summary>One block walked backwards, from the locals live after it to those live before it.</summary>
    private sealed class Walk(MirFunction function, TypeTable types, HashSet<MirLocal> live)
    {
        /// <summary>The fields of each record written, after the point the walk is at, before anything reads it.</summary>
        private readonly Dictionary<MirLocal, HashSet<int>> _fields = [];

        /// <summary>The statement that takes the address a call writes its result at, and the local it writes.</summary>
        private (MirStatement Taken, MirLocal Written)? _into;

        public void Through(MirBlock block)
        {
            _into = Into(block);
            Through(block.Terminator);
            for (var statement = block.Statements.Count - 1; statement >= 0; statement--)
            {
                Through(block.Statements[statement]);
            }
        }

        /// <summary>
        /// The local a call that ends <paramref name="block"/> writes its result into whole, and the statement of the
        /// block that takes its address for it; null when the call writes none, or takes the address elsewhere.
        /// </summary>
        private static (MirStatement Taken, MirLocal Written)? Into(MirBlock block)
        {
            if (block.Terminator is not MirCall { Into: true, Arguments: [MirRead { Local: var address }, ..] })
            {
                return null;
            }

            foreach (var statement in block.Statements)
            {
                if (statement is MirAssign { Value: MirAddress { Of: { Steps.Count: 0 } whole } } assign && assign.Target == address)
                {
                    return (statement, whole.Local);
                }
            }

            return null;
        }

        private void Through(MirTerminator terminator)
        {
            if (terminator is MirCall { Destination: { } written })
            {
                live.Remove(written);
            }

            if (_into is { Written: var into })
            {
                live.Remove(into);
            }

            Read(Named.In(terminator));
        }

        private void Through(MirStatement statement)
        {
            if (statement is MirAssign assign)
            {
                live.Remove(assign.Target);
                if (_into is { } into && into.Taken == statement)
                {
                    return;
                }

                Read(Named.In(assign.Value));
                return;
            }

            if (statement is MirCopy { To.Steps.Count: 0 } copy)
            {
                live.Remove(copy.To.Local);
                Read(Named.In(copy.From));
                return;
            }

            if (Field(statement) is { } field)
            {
                Written(field.Record, field.Index);
                Read(field.Value);
                return;
            }

            Read(Named.In(statement));
        }

        /// <summary>A write of one whole field of a record local, the field, and the locals the value it writes names.</summary>
        private static (MirLocal Record, int Index, IEnumerable<MirLocal> Value)? Field(MirStatement statement)
        {
            if (statement is MirPut { Target: { Steps: [MirField field] } target } put)
            {
                return (target.Local, field.Field, Named.In(put.Value));
            }

            if (statement is MirCopy { To: { Steps: [MirField copied] } to } copy)
            {
                return (to.Local, copied.Field, Named.In(copy.From));
            }

            return null;
        }

        /// <summary>Field <paramref name="index"/> of <paramref name="record"/> written: once every field is, the record is written whole.</summary>
        private void Written(MirLocal record, int index)
        {
            if (!_fields.TryGetValue(record, out var fields))
            {
                fields = [];
                _fields[record] = fields;
            }

            fields.Add(index);
            if (types[function.Locals[record.Index].Type] is ConcreteRecord { Fields.Count: var count } && fields.Count == count)
            {
                live.Remove(record);
            }
        }

        /// <summary><paramref name="locals"/> read: each is live, and the fields written after the read count for nothing before it.</summary>
        private void Read(IEnumerable<MirLocal> locals)
        {
            foreach (var local in locals)
            {
                live.Add(local);
                _fields.Remove(local);
            }
        }
    }

    /// <summary>Every local a node names.</summary>
    private sealed class Named : MirRewriter
    {
        private readonly HashSet<MirLocal> _named = [];

        public static IEnumerable<MirLocal> In(MirTerminator terminator)
        {
            var named = new Named();
            terminator.Accept(named);
            return named._named;
        }

        public static IEnumerable<MirLocal> In(MirStatement statement)
        {
            var named = new Named();
            statement.Accept(named);
            return named._named;
        }

        public static IEnumerable<MirLocal> In(MirRvalue value)
        {
            var named = new Named();
            value.Accept(named);
            return named._named;
        }

        public static IEnumerable<MirLocal> In(MirOperand operand)
        {
            var named = new Named();
            operand.Accept(named);
            return named._named;
        }

        public static IEnumerable<MirLocal> In(MirPlace place)
        {
            var named = new Named();
            named.Place(place);
            return named._named;
        }

        /// <summary>A call's destination is written, not read: the arguments alone are read.</summary>
        public override MirTerminator VisitCall(MirCall call)
        {
            foreach (var argument in call.Arguments)
            {
                argument.Accept(this);
            }

            return call;
        }

        protected override MirLocal Local(MirLocal local)
        {
            _named.Add(local);
            return local;
        }
    }
}
