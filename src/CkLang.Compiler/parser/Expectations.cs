namespace CkLang.Compiler.Parser;

/// <summary>What the parser names when a token is not what it expected, in the words of "expected X, found Y".</summary>
public static class Expectations
{
    public const string ModuleName = "a module name";
    public const string EffectName = "an effect name";
    public const string FunctionName = "a function name";
    public const string ConstantName = "a constant name";
    public const string TypeName = "a type name";
    public const string TraitName = "a trait name";
    public const string RecordName = "a record name";
    public const string DataName = "a data type name";
    public const string VariantName = "a variant name";
    public const string FieldName = "a field name";
    public const string BindingName = "a binding name";
    public const string Pattern = "a pattern: a variant, an integer, `true`, `false` or a binding name";
    public const string Case = "the case `is` tests: a variant or a type";
    public const string Item = "`fn`, `const`, `record`, `data`, `effect`, `newtype`, `type`, `trait`, `impl`, `mock`, `actor` or `operator`";
    public const string MockMember = "`let` or `fn`: a mock holds its state and its functions";
    public const string ActorMember = "`let` or `fn`: an actor holds its fields and its functions";
    public const string TraitMember = "`fn` or a field, `name: …`: a trait holds its fields and its methods, an impl its fields' values and its methods";
    public const string Body = "`=` or a block";
    public const string AfterResult = "`=`, a block or the next item: a `where` and an effect row come before `->`";
    public const string Bound = "a bound: a number, or a constant as `steps` or `Life::steps`";
    public const string Expression = "an expression";
    public const string Step = "a step: a function by its name or its path, or a lambda of one typed parameter, as `(n: Int) => n * 2`";
    public const string PathName = "a name: a path is written `a::b`, and a coercion `(n)::<i8>`";
    public const string Fixity = "`infix` or `prefix`";
    public const string Glyph = "an operator glyph or word";
    public const string Comparison = "a comparison, as `<=`";

    /// <summary>What was found when the file ran out.</summary>
    public const string EndOfFile = "the end of the file";
}
