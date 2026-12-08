namespace CkLang.Compiler.Parser.Ast;

/// <summary>One method per item kind, so a new kind is a compile error in every pass until it handles it.</summary>
public interface IItemVisitor
{
    void VisitFn(FnDecl fn);

    void VisitLeaf(LeafDecl leaf);

    void VisitAlias(AliasDecl alias);

    void VisitNewtype(NewtypeDecl newtype);

    void VisitDistinct(DistinctDecl distinct);

    void VisitOperator(OperatorDecl declaration);

    void VisitConst(ConstDecl constant);

    void VisitRecord(RecordDecl record);

    void VisitData(DataDecl data);

    void VisitEffect(EffectDecl effect);

    void VisitTrait(TraitDecl trait);

    void VisitImpl(ImplDecl impl);

    void VisitMock(MockBlock mock);

    void VisitActor(ActorDecl actor);
}
