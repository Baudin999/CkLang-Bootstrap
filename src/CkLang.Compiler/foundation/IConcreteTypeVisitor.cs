namespace CkLang.Compiler.Foundation;

/// <summary>One method per kind of concrete type, so a new kind is a compile error in every reader until it handles it.</summary>
public interface IConcreteTypeVisitor<out T>
{
    T VisitInteger(ConcreteInteger integer);

    T VisitBool(ConcreteBool truth);

    T VisitFloat(ConcreteFloat number);

    T VisitRecord(ConcreteRecord record);

    T VisitData(ConcreteData data);

    T VisitList(ConcreteList list);

    T VisitAddress(ConcreteAddress address);

    T VisitClosure(ConcreteClosure closure);
}
