namespace CkLang.Compiler.Hir.Types;

/// <summary>One method per form of <see cref="TypeGuard"/>, so a new form is a compile error at every site that tells them apart.</summary>
public interface ITypeGuardVisitor<out T>
{
    T VisitNone(NoGuard none);

    T VisitUnion(UnionGuard union);

    T VisitGiving(GivingGuard giving);

    T VisitEither(EitherGuard either);

    T VisitInstances(InstancesGuard instances);
}
