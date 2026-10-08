using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// An expression's value: the place it lies, and the type stored there. A computed scalar lies in a word, whose
/// stored type is Int whatever the expression's own type. A constant lies in no place: it is the word
/// <see cref="Constant"/>, which each instruction that reads it carries.
/// </summary>
public sealed record LoweredValue(IrPlace? Lies, CkType Stored, long? Constant = null)
{
    /// <summary>Where the value lies. A constant lies nowhere, and is only ever read as a word.</summary>
    public IrPlace Place => Lies ?? throw new InvalidOperationException($"the constant {Constant} lies in no place");
}
