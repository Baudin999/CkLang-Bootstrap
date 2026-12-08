namespace CkLang.Compiler.Hir.Types;

/// <summary>One method per kind of type, so a new kind is a compile error in every pass until it handles it.</summary>
public interface ICkTypeVisitor<out T>
{
    T VisitInteger(IntegerType integer);

    T VisitBool(BoolType truth);

    T VisitChar(CharType character);

    T VisitFloat(FloatType number);

    T VisitList(ListType list);

    T VisitRecord(RecordType record);

    T VisitData(DataType data);

    T VisitDistinct(DistinctType distinct);

    T VisitUnion(UnionType union);

    T VisitUnit(UnitType unit);

    T VisitFn(FnType fn);

    T VisitParameter(TypeParameter parameter);

    T VisitValue(ValueArgument value);

    T VisitSize(ComputedSize size);

    T VisitSet(FieldSetType set);

    T VisitError(ErrorType error);
}
