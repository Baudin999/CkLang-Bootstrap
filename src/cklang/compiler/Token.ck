mod Token

// The token vocabulary of CkLang. Source of the spellings: Grammar.ckx
// §3.1 (the vocabulary is the productions' quoted spellings). Until a
// machine gate reconciles this list against Grammar.ckx in both
// directions, this file claims nothing beyond what its tests exercise.

// A span is byte offsets into the source of one module file — the lexer
// never copies text; every downstream reader slices the source by span.
record Span { start: Int, end: Int }

data TokenKind {
   // ── token classes (Grammar.ckx TokenClass) ──
   Ident,
   IntLit,
   FloatLit,
   StrLit,
   CharLit,
   PatternLit,
   Glyph,          // ONE operator-glyph token; membership is Operators.ck's

   // ── keywords — every quoted alpha spelling a production mentions ──
   KwMod,          // 'mod'
   KwProvides,     // 'provides'
   KwOr,           // 'or'      — the one type-position word operator
   KwFn,           // 'fn'
   KwFnTy,         // 'Fn'      — the fn-type head
   KwRecord,       // 'record'
   KwComposes,     // 'composes'
   KwData,         // 'data'
   KwNewtype,      // 'newtype'
   KwType,         // 'type'
   KwConst,        // 'const'
   KwRec,          // 'rec'
   KwEffect,       // 'effect'
   KwWhere,        // 'where'
   KwIs,           // 'is'
   KwAnd,          // 'and'
   KwNot,          // 'not'
   KwIntrinsic,    // 'intrinsic'
   KwTrait,        // 'trait'
   KwImpl,         // 'impl'
   KwActor,        // 'actor'
   KwReceive,      // 'receive'
   KwConcurrency,  // 'concurrency'
   KwTest,         // 'test'
   KwSeed,         // 'seed'
   KwState,        // 'state'
   KwOperator,     // 'operator'
   KwLet,          // 'let'
   KwMut,          // 'mut'
   KwDefer,        // 'defer'
   KwReturn,       // 'return'
   KwTrap,         // 'trap'
   KwWhile,        // 'while'
   KwFor,          // 'for'
   KwIn,           // 'in'
   KwIf,           // 'if'
   KwElse,         // 'else'
   KwMatch,        // 'match'
   KwWhen,         // 'when'
   KwTrue,         // 'true'
   KwFalse,        // 'false'
   KwWith,         // 'with'

   // ── punctuation — every quoted symbol spelling a production mentions ──
   LBrace,         // '{'
   RBrace,         // '}'
   LParen,         // '('
   RParen,         // ')'
   LBracket,       // '['
   RBracket,       // ']'
   LPipeParen,     // '(|'
   RPipeParen,     // '|)'
   Lt,             // '<'
   Gt,             // '>'
   ColonColon,     // '::'
   Colon,          // ':'
   Semi,           // ';'
   Comma,          // ','
   Dot,            // '.'
   DotDot,         // '..'
   DotDotEq,       // '..='
   Arrow,          // '->'
   FatArrow,       // '=>'
   Eq,             // '='
   Underscore,     // '_'

   // ── structure ──
   Eof,
   Error,
}

record Token { kind: TokenKind, span: Span }
