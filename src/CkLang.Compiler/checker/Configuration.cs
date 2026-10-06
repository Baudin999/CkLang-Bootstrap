using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>The config file a build resolves its effects by: its name, and its tree when the project has one.</summary>
public sealed record Configuration(string Name, ConfigFile? File);
