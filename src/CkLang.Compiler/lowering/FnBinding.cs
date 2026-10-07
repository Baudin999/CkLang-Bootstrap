namespace CkLang.Compiler.Lowering;

/// <summary>
/// What a parameter of type `Fn` binds at a call: a <see cref="Closure"/>, a lambda and the scope it was written in,
/// or a <see cref="PassedFunction"/>, a function passed by its name. Nothing of it exists at run time. <see cref="Key"/>
/// names it in a specialization's key, so a wrapped callee takes one specialization per binding.
/// </summary>
public abstract record FnBinding(string Key);
