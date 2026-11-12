using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// What `T::checked(e)` answers, <see cref="Answer"/>, the union `T or IntegerBound`: the value of e, of the integer type
/// <see cref="Type"/>, when every claim of its arithmetic holds, and else the variant of <see cref="Bound"/> that
/// <see cref="Cases"/> names for the error the first claim that fails would raise outside `checked`.
/// </summary>
public sealed record CheckedArithmetic(IntegerType Type, DataType Bound, UnionType Answer, IReadOnlyDictionary<RaiseKind, CheckedRecord> Cases);
