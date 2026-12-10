using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>A value a static object holds, of <see cref="Type"/>: a scalar, a variant that holds nothing, or a list or a record of such values.</summary>
public abstract record MirStaticValue(TypeId Type);

/// <summary>A scalar: an integer's or a Bool's value, or a float's IEEE 754 encoding, its bits read as an unsigned integer.</summary>
public sealed record MirStaticScalar(Int128 Value, TypeId Type) : MirStaticValue(Type);

/// <summary>A list whose first slots hold <see cref="Elements"/>, one each, every other slot empty.</summary>
public sealed record MirStaticList(IReadOnlyList<MirStaticValue> Elements, TypeId Type) : MirStaticValue(Type);

/// <summary>A data value of a variant that holds nothing: its tag, <see cref="Tag"/>, and a payload of zeros.</summary>
public sealed record MirStaticData(int Tag, TypeId Type) : MirStaticValue(Type);

/// <summary>A record whose field i holds <c>Fields[i]</c>, in source order.</summary>
public sealed record MirStaticRecord(IReadOnlyList<MirStaticValue> Fields, TypeId Type) : MirStaticValue(Type);
