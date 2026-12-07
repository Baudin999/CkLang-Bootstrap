using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The code of one function as its selection writes it, one line at a time, and the code points of its own its
/// selection jumps to, each named by its stem and a number no other one of the function takes: the one owner of the
/// function's local labels.
/// </summary>
public sealed class MachineCode
{
    private readonly List<IrMachine> _lines = [];
    private int _points;

    public IReadOnlyList<IrMachine> Lines => _lines;

    /// <summary>All 64 bits of <paramref name="register"/>, or the float register whole.</summary>
    public static IrMachineOperand.Register Quad(IrRegister register) => new(register, Word.Bits);

    /// <summary>The low <paramref name="bits"/> of the word register <paramref name="register"/>.</summary>
    public static IrMachineOperand.Register Named(IrRegister register, int bits) => new(register, bits);

    public static IrMachineOperand.Immediate Immediate(long value) => new(value);

    /// <summary>The memory <paramref name="offset"/> bytes from the address <paramref name="register"/> holds.</summary>
    public static IrMachineOperand.Memory At(int offset, IrRegister register) => new(offset, register, null, 1);

    public void Op(IrOpcode opcode, params IrMachineOperand[] operands) => _lines.Add(new IrMachine.Op(opcode, operands));

    /// <summary>A jump to <paramref name="to"/> when the flags hold <paramref name="when"/>.</summary>
    public void JumpWhen(IrCondition when, IrDestination to) => _lines.Add(new IrMachine.Jump(when, to));

    /// <summary>A jump to <paramref name="to"/>, always.</summary>
    public void Jump(IrDestination to) => _lines.Add(new IrMachine.Jump(null, to));

    public void Set(IrCondition when, IrMachineOperand into) => _lines.Add(new IrMachine.Set(when, into));

    public void Call(string symbol) => _lines.Add(new IrMachine.Call(symbol));

    public void Point(IrLabel label) => _lines.Add(new IrMachine.Point(label));

    /// <summary>A code point of the function's own, named <paramref name="stem"/> and a number no other one of it takes.</summary>
    public IrLabel Fresh(string stem) => new(string.Create(CultureInfo.InvariantCulture, $"{stem}_{_points++}"));
}
