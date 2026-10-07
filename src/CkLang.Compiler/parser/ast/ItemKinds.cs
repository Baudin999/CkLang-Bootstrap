namespace CkLang.Compiler.Parser.Ast;

/// <summary>A file's items sorted by kind once, each kind in source order.</summary>
public sealed class ItemKinds : IItemVisitor
{
    private readonly List<FnDecl> _fns = [];
    private readonly List<LeafDecl> _leaves = [];
    private readonly List<AliasDecl> _aliases = [];
    private readonly List<NewtypeDecl> _newtypes = [];
    private readonly List<OperatorDecl> _operators = [];
    private readonly List<ConstDecl> _consts = [];
    private readonly List<RecordDecl> _records = [];
    private readonly List<DataDecl> _data = [];
    private readonly List<EffectDecl> _effects = [];
    private readonly List<TraitDecl> _traits = [];
    private readonly List<ImplDecl> _impls = [];

    public ItemKinds(IEnumerable<Item> items)
    {
        foreach (var item in items)
        {
            item.Accept(this);
        }
    }

    public IReadOnlyList<FnDecl> Fns => _fns;

    public IReadOnlyList<LeafDecl> Leaves => _leaves;

    public IReadOnlyList<AliasDecl> Aliases => _aliases;

    public IReadOnlyList<NewtypeDecl> Newtypes => _newtypes;

    public IReadOnlyList<OperatorDecl> Operators => _operators;

    public IReadOnlyList<ConstDecl> Consts => _consts;

    public IReadOnlyList<RecordDecl> Records => _records;

    public IReadOnlyList<DataDecl> Data => _data;

    public IReadOnlyList<EffectDecl> Effects => _effects;

    public IReadOnlyList<TraitDecl> Traits => _traits;

    public IReadOnlyList<ImplDecl> Impls => _impls;

    void IItemVisitor.VisitFn(FnDecl fn) => _fns.Add(fn);

    void IItemVisitor.VisitLeaf(LeafDecl leaf) => _leaves.Add(leaf);

    void IItemVisitor.VisitAlias(AliasDecl alias) => _aliases.Add(alias);

    void IItemVisitor.VisitNewtype(NewtypeDecl newtype) => _newtypes.Add(newtype);

    void IItemVisitor.VisitOperator(OperatorDecl declaration) => _operators.Add(declaration);

    void IItemVisitor.VisitConst(ConstDecl constant) => _consts.Add(constant);

    void IItemVisitor.VisitRecord(RecordDecl record) => _records.Add(record);

    void IItemVisitor.VisitData(DataDecl data) => _data.Add(data);

    void IItemVisitor.VisitEffect(EffectDecl effect) => _effects.Add(effect);

    void IItemVisitor.VisitTrait(TraitDecl trait) => _traits.Add(trait);

    void IItemVisitor.VisitImpl(ImplDecl impl) => _impls.Add(impl);
}
