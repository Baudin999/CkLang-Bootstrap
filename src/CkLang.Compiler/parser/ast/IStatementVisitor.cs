namespace CkLang.Compiler.Parser.Ast;

/// <summary>One method per statement node, so a new node is a compile error in every pass until it handles it.</summary>
public interface IStatementVisitor
{
    void VisitLet(LetStatement let);

    void VisitWrite(WriteStatement write);

    void VisitAssign(AssignStatement assign);

    void VisitRegion(RegionStatement region);

    void VisitWhile(WhileStatement loop);

    void VisitIf(IfStatement statement);

    void VisitMatch(MatchStatement statement);

    void VisitFor(ForStatement loop);
}
