// tree-sitter grammar for CkLang.
//
// Canonical surface: language.md (EBNF) + tests/corpus/**. The grammar's job is
// richer than "does it parse": every identifier is given a ROLE node so the Zed
// queries can do context-aware highlighting without a symbol table — parameter
// vs let vs `let mut` vs actor-scope state vs pattern binding vs effect
// capability vs coercion target are all distinct positions in the tree.

const PREC = {
  // operator table, Operators.ck / language.md
  or: 0,
  and: 1,
  bit_or: 2,
  bit_xor: 3,
  bit_and: 4,
  equality: 5,
  comparison: 6,
  shift: 7,
  concat: 8,
  additive: 9,
  multiplicative: 10,
  unary: 11,
  range: 12,
  with: -1,
  scoped: 14, // `::` chains: paths, coercion, specialization
  call: 15,
  projection: 16,
};

module.exports = grammar({
  name: 'cklang',

  extras: $ => [/[\s\r\n]+/, $.line_comment, $.doc_comment],

  word: $ => $.identifier,

  conflicts: $ => [
    // `fn f() effect Log { … }` — the row on a bodyless fn vs a following
    // top-level `effect` declaration; body content disambiguates via GLR
    [$.function],
    // `Counter::Inc` — record-type path vs scoped value expression; the
    // presence of a `{ … }` initializer decides, so GLR keeps both alive
    [$._expression, $.path],
    // `(x) => …` lambda parameter vs `(x)` parenthesized expression
    [$._expression, $.parameter_identifier],
    // `= {}` — empty fn-body block vs the turbofished empty literal
    [$.block, $.empty_literal],
  ],

  supertypes: $ => [$._expression, $._pattern, $._type, $._item, $._statement],

  rules: {
    // ── compilation unit ────────────────────────────────────────────────
    source_file: $ => seq(
      repeat($._item),
    ),

    _item: $ => choice(
      $.module_declaration,
      $.prose,
      $.config_block,
      $.type_alias,
      $.newtype_declaration,
      $.record_declaration,
      $.data_declaration,
      $.trait_declaration,
      $.effect_declaration,
      $.operator_declaration,
      $.impl_block,
      $.const_declaration,
      $.function,
      $.actor_declaration,
    ),

    module_declaration: $ => seq(
      'mod',
      field('name', $.module_identifier),
      optional(seq('provides', field('capability', $.effect_identifier))),
    ),

    // `config { Log <- StdoutLog }` — the compile-time DI wiring
    config_block: $ => seq(
      'config', '{',
      repeat($.config_binding),
      '}',
    ),

    config_binding: $ => seq(
      field('capability', $.effect_identifier),
      '<-',
      field('provider', $.module_identifier),
      optional(','),
    ),

    // `"""…"""` module prose (headers)
    prose: _ => token(seq('"""', repeat(choice(/[^"]/, /"[^"]/, /""[^"]/)), '"""')),

    // ── type declarations ───────────────────────────────────────────────
    type_alias: $ => seq(
      'type',
      field('name', $.type_identifier),
      optional(field('generics', $.generic_parameters)),
      '=',
      field('target', $._type),
    ),

    newtype_declaration: $ => seq(
      'newtype',
      field('name', $.type_identifier),
      optional(field('generics', $.generic_parameters)),
      optional(choice(
        seq('=', field('representation', $._type)),
        field('metadata', $.metadata_block),
      )),
      optional($.composes_clause),
    ),

    metadata_block: $ => seq(
      '{',
      repeat(seq($.metadata_entry, optional(','))),
      '}',
    ),

    metadata_entry: $ => seq(
      field('key', $.identifier),
      ':',
      field('value', choice($.int_literal, $.bool_literal)),
    ),

    composes_clause: $ => seq(
      'composes',
      sep1(field('trait', $._type), ','),
    ),

    record_declaration: $ => seq(
      'record',
      field('name', $.type_identifier),
      optional(field('generics', $.generic_parameters)),
      optional($.composes_clause),
      '{',
      repeat(seq($.field_declaration, optional(','))),
      '}',
    ),

    field_declaration: $ => seq(
      field('name', $.field_identifier),
      ':',
      field('type', $._type),
      optional(seq('=', field('default', $._expression))),
    ),

    data_declaration: $ => seq(
      'data',
      field('name', $.type_identifier),
      optional(field('generics', $.generic_parameters)),
      optional($.composes_clause),
      '{',
      repeat(seq($.variant, optional(','))),
      '}',
    ),

    variant: $ => seq(
      field('name', $.variant_identifier),
      // `AdminRole::<Admin>` — a variant pinned by specialization
      optional(seq('::', field('arguments', $.type_arguments))),
      optional(choice(
        seq('(', sep1(field('payload', $._type), ','), ')'),
        // `UserGrant::<User> { apps: List<String, 8> }` — named payload
        seq('{', repeat(seq($.field_declaration, optional(','))), '}'),
      )),
    ),

    trait_declaration: $ => seq(
      'trait',
      field('name', $.type_identifier),
      optional(field('generics', $.generic_parameters)),
      optional($.composes_clause),
      '{',
      repeat(choice(
        $.function,
        $.const_declaration,
        seq($.field_declaration, optional(',')),
      )),
      '}',
    ),

    effect_declaration: $ => seq(
      'effect',
      field('name', $.effect_identifier),
      optional(field('generics', $.generic_parameters)),
      '{',
      repeat(choice(
        $.function,
        $.test_block,
      )),
      '}',
    ),

    // the mandatory effect mock: `test { state { … } fn … seed fn … }`
    test_block: $ => seq(
      'test', '{',
      repeat(choice(
        $.state_block,
        $.function,
      )),
      '}',
    ),

    state_block: $ => seq(
      'state', '{',
      repeat(seq(alias($.field_declaration, $.state_field), optional(','))),
      '}',
    ),

    operator_declaration: $ => seq(
      'operator',
      field('fixity', choice('prefix', 'infix')),
      field('symbol', $.operator_symbol),
      '{',
      'precedence', ':', field('precedence', $.int_literal), optional(','),
      optional(seq('trait', ':', field('trait', $._type), optional(','))),
      '}',
      field('parameters', $.parameters),
      '->',
      field('return_type', $._type),
      '=',
      field('body', $._expression),
    ),

    operator_symbol: _ => token(prec(1, choice(
      '-', '~', '!', '*', '/', '%', '+', '++', '<<', '>>',
      '<', '<=', '>', '>=', '==', '!=', '&', '^', '|', '&&', '||',
    ))),

    impl_block: $ => seq(
      'impl',
      field('trait', $._type),
      optional($.where_clause),
      '{',
      repeat(choice($.function, $.const_declaration)),
      '}',
    ),

    const_declaration: $ => seq(
      'const',
      field('name', alias($.identifier, $.const_identifier)),
      optional(seq(':', field('type', $._type))),
      optional(seq('=', field('value', $._expression))),
      optional(';'),
    ),

    // ── functions ───────────────────────────────────────────────────────
    function: $ => seq(
      optional(field('test', 'test')),
      optional(field('seed', 'seed')),
      'fn',
      optional($.recursion_bound),
      field('name', $.function_identifier),
      optional(field('generics', $.generic_parameters)),
      field('parameters', $.parameters),
      optional(seq('->', field('return_type', $._type))),
      optional($.effect_row),
      optional($.where_clause),
      optional(field('body', choice(
        $.block,
        seq('=', choice($._expression, $.block)),
      ))),
    ),

    recursion_bound: $ => seq('rec', '<', field('bound', $.int_literal), '>'),

    parameters: $ => seq(
      '(',
      optional(sep1($.parameter, ',')),
      optional(','),
      ')',
    ),

    parameter: $ => seq(
      field('name', $.parameter_identifier),
      optional(seq(':', field('type', $._type))),
    ),

    // `effect Log, Net` — the capability manifest on a signature
    effect_row: $ => seq(
      'effect',
      sep1(field('capability', alias($.path, $.effect_capability)), ','),
    ),

    where_clause: $ => seq('where', $._constraint),

    _constraint: $ => choice(
      $.type_predicate,
      $.constraint_conjunction,
    ),

    constraint_conjunction: $ => prec.left(seq($._constraint, 'and', $._constraint)),

    type_predicate: $ => seq(
      field('subject', $.type_identifier),
      'is',
      optional('not'),
      field('candidate', $._type),
      // the predicate's own `or` list binds tighter than a `union_type`
      repeat(prec(1, seq('or', field('candidate', $._type)))),
    ),

    // ── generics ────────────────────────────────────────────────────────
    generic_parameters: $ => seq(
      '<',
      sep1($.generic_parameter, ','),
      optional(','),
      '>',
    ),

    generic_parameter: $ => seq(
      field('name', alias($.identifier, $.type_parameter_identifier)),
      optional(seq(':', field('kind', $._type))),
    ),

    // ── types ───────────────────────────────────────────────────────────
    _type: $ => choice(
      $.type_path,
      $.generic_type,
      $.tuple_type,
      $.function_type,
      $.union_type,
      $.wildcard_type,
    ),

    type_path: $ => sep1(field('segment', $.type_identifier), '::'),

    generic_type: $ => seq(
      field('base', $.type_path),
      field('arguments', $.type_arguments),
    ),

    type_arguments: $ => seq(
      '<',
      sep1(choice($._type, $.int_literal, $.string_literal, $.size_expression), ','),
      optional(','),
      '>',
    ),

    // `String<sa + sb>` — compile-time size arithmetic in argument position
    size_expression: $ => prec.left(seq(
      choice($._type, $.int_literal),
      repeat1(seq(choice('+', '-', '*'), choice($._type, $.int_literal))),
    )),

    tuple_type: $ => seq(
      '(|',
      optional(sep1($.tuple_type_member, ',')),
      '|)',
    ),

    tuple_type_member: $ => seq(
      optional(seq(field('name', $.field_identifier), ':')),
      field('type', $._type),
    ),

    function_type: $ => prec.right(seq(
      'fn', '(',
      optional(sep1($._type, ',')),
      ')', '->',
      $._type,
    )),

    union_type: $ => prec.left(seq($._type, 'or', $._type)),

    wildcard_type: _ => '_',

    // ── actors ──────────────────────────────────────────────────────────
    actor_declaration: $ => seq(
      'actor',
      field('name', $.type_identifier),
      '{',
      repeat(choice(
        // actor-scope `let mut` IS the persistent state — its own node
        alias($.let_declaration, $.state_declaration),
        $.function,
        $.test_block,
      )),
      '}',
    ),

    // ── statements ──────────────────────────────────────────────────────
    block: $ => seq(
      '{',
      repeat($._statement),
      optional(field('value', $._expression)),
      '}',
    ),

    _statement: $ => choice(
      $.let_declaration,
      $.expression_statement,
      $.return_statement,
      $.defer_statement,
      $.catch_statement,
      $.for_statement,
      $.while_statement,
      $.const_declaration,
    ),

    let_declaration: $ => seq(
      'let',
      optional(field('mutable', 'mut')),
      field('pattern', $._pattern),
      optional(seq(':', field('type', $._type))),
      '=',
      field('value', $._expression),
      ';',
    ),

    expression_statement: $ => seq($._expression, ';'),

    return_statement: $ => seq('return', optional($._expression), ';'),

    defer_statement: $ => seq(
      'defer',
      choice(
        seq($.block, optional(';')),
        seq($._expression, ';'),
      ),
    ),

    catch_statement: $ => seq(
      choice('catch', 'trap'), '(',
      field('pattern', $._pattern),
      ')',
      field('body', $.block),
    ),

    for_statement: $ => seq(
      'for',
      field('pattern', $._pattern),
      'in',
      field('iterable', $._expression),
      field('body', $.block),
    ),

    while_statement: $ => seq(
      'while',
      token.immediate('<'),
      field('bound', $.int_literal),
      '>',
      field('condition', $._expression),
      field('body', $.block),
    ),

    // ── expressions ─────────────────────────────────────────────────────
    _expression: $ => choice(
      $.identifier,
      $.trait_reference,
      $.intrinsic_reference,
      $.int_literal,
      $.float_literal,
      $.bool_literal,
      $.char_literal,
      $.string_literal,
      $.pattern_literal,
      $.list_expression,
      $.tuple_expression,
      $.record_expression,
      $.empty_literal,
      $.call_expression,
      $.projection_expression,
      $.index_expression,
      $.scoped_expression,
      $.specialization_expression,
      $.qualified_type_expression,
      $.unary_expression,
      $.binary_expression,
      $.range_expression,
      $.with_expression,
      $.match_expression,
      $.if_expression,
      $.lambda_expression,
      $.parenthesized_expression,
    ),

    // `trait.add(a, b)` in operator bodies — dispatch through the declared trait
    trait_reference: _ => 'trait',
    // `intrinsic.iadd` — a floor leaf: one machine emission, verbatim
    intrinsic_reference: _ => 'intrinsic',

    parenthesized_expression: $ => seq('(', $._expression, ')'),

    list_expression: $ => seq(
      '[',
      optional(sep1(choice($._expression, $.spread_expression), ',')),
      optional(','),
      ']',
    ),

    spread_expression: $ => seq('..', $._expression),

    tuple_expression: $ => seq(
      '(|',
      optional(sep1($.tuple_member, ',')),
      optional(','),
      '|)',
    ),

    // members may be named: `(| handle: addr, arena: a |)`
    tuple_member: $ => seq(
      optional(seq(field('name', $.field_identifier), ':')),
      field('value', $._expression),
    ),

    record_expression: $ => prec.dynamic(-1, seq(
      field('type', $.path),
      '{',
      optional(sep1($.field_initializer, ',')),
      optional(','),
      '}',
    )),

    // `{}::<Admin>` — the empty literal, typed by the universal turbofish
    empty_literal: _ => prec.dynamic(-1, seq('{', '}')),

    field_initializer: $ => seq(
      field('name', $.field_identifier),
      ':',
      field('value', $._expression),
    ),

    // a `::`-joined name chain used in value positions: `Counter::Inc`, `LogLevel::Trace`
    path: $ => prec.right(sep1(field('segment', $.identifier), '::')),

    call_expression: $ => prec(PREC.call, seq(
      field('function', $._expression),
      field('arguments', $.arguments),
    )),

    arguments: $ => seq(
      '(',
      optional(sep1($._expression, ',')),
      optional(','),
      ')',
    ),

    projection_expression: $ => prec(PREC.projection, seq(
      field('value', $._expression),
      '.',
      field('field', $.field_identifier),
    )),

    index_expression: $ => prec(PREC.call, seq(
      field('value', $._expression),
      '[',
      field('index', $._expression),
      ']',
    )),

    // `Add<i64, i64, i64>::add(a, b)` — the bare-angle qualified trait call:
    // a generic type in value position, always continued by `::member`
    qualified_type_expression: $ => prec.dynamic(1, seq(
      field('type', $.path),
      field('arguments', $.type_arguments),
    )),

    // `x::member` — module path step OR coercion (`42::u8`); one surface, the
    // queries disambiguate by case and by the scalar roster
    scoped_expression: $ => prec.left(PREC.scoped, seq(
      field('value', $._expression),
      '::',
      field('member', choice($.identifier, alias($.generic_type, $.coercion_type))),
    )),

    // `Floor::load::<u8>` — turbofish specialization
    specialization_expression: $ => prec.left(PREC.scoped, seq(
      field('value', $._expression),
      '::',
      field('arguments', $.type_arguments),
    )),

    unary_expression: $ => prec(PREC.unary, seq(
      field('operator', choice('-', '~', '!')),
      field('operand', $._expression),
    )),

    binary_expression: $ => {
      const table = [
        ['||', PREC.or], ['&&', PREC.and], ['and', PREC.and],
        ['|', PREC.bit_or], ['^', PREC.bit_xor], ['&', PREC.bit_and],
        ['==', PREC.equality], ['!=', PREC.equality],
        ['<', PREC.comparison], ['<=', PREC.comparison],
        ['>', PREC.comparison], ['>=', PREC.comparison],
        ['<<', PREC.shift], ['>>', PREC.shift],
        ['++', PREC.concat],
        ['+', PREC.additive], ['-', PREC.additive],
        ['*', PREC.multiplicative], ['/', PREC.multiplicative], ['%', PREC.multiplicative],
      ];
      return choice(...table.map(([op, p]) => prec.left(p, seq(
        field('left', $._expression),
        field('operator', op),
        field('right', $._expression),
      ))));
    },

    range_expression: $ => prec.left(PREC.range, seq(
      field('start', $._expression),
      '..',
      field('end', $._expression),
    )),

    // `v with { f: e }` (copy) / `v with mut { f: e }` / `v with mut expr` (whole-value)
    with_expression: $ => prec.left(PREC.with, seq(
      field('target', $._expression),
      'with',
      optional(field('mutable', 'mut')),
      field('update', choice($.field_block, $._expression)),
    )),

    field_block: $ => seq(
      '{',
      sep1($.field_initializer, ','),
      optional(','),
      '}',
    ),

    match_expression: $ => seq(
      'match',
      field('scrutinee', $._expression),
      '{',
      repeat($.match_arm),
      '}',
    ),

    match_arm: $ => seq(
      field('pattern', $._pattern),
      optional(seq('when', field('guard', $._expression))),
      '->',
      field('value', choice($._expression, $.block)),
      optional(','),
    ),

    if_expression: $ => choice(
      prec.right(seq(
        'if',
        field('condition', $._expression),
        field('consequence', $.block),
        optional(seq('else', field('alternative', choice($.block, $.if_expression)))),
      )),
      // `if a then b else c` — the expression form
      prec.right(seq(
        'if',
        field('condition', $._expression),
        'then',
        field('consequence', $._expression),
        optional(seq('else', field('alternative', $._expression))),
      )),
    ),

    lambda_expression: $ => prec.right(seq(
      field('parameters', $.lambda_parameters),
      '=>',
      field('body', choice($._expression, $.block)),
    )),

    lambda_parameters: $ => seq(
      '(',
      optional(sep1($.parameter, ',')),
      ')',
    ),

    // ── patterns ────────────────────────────────────────────────────────
    _pattern: $ => choice(
      $.binding_pattern,
      $.wildcard_pattern,
      $.constructor_pattern,
      $.variant_pattern,
      $.record_pattern,
      $.list_pattern,
      $.tuple_pattern,
      $.literal_pattern,
      $.typed_pattern,
    ),

    // a name BORN here — a new binding entering scope from a destructure
    binding_pattern: $ => $.identifier,

    wildcard_pattern: _ => '_',

    constructor_pattern: $ => prec.dynamic(1, seq(
      field('type', $.path),
      '(',
      optional(sep1($._pattern, ',')),
      ')',
    )),

    // `Maybe::None`, `Suit::Hearts` — a payloadless variant named by a
    // qualified path (≥2 segments, so a bare name stays a binding_pattern)
    variant_pattern: $ => field('type', alias($.qualified_path, $.path)),

    qualified_path: $ => seq(
      field('segment', $.identifier),
      repeat1(seq('::', field('segment', $.identifier))),
    ),

    record_pattern: $ => prec.dynamic(1, seq(
      field('type', $.path),
      '{',
      optional(sep1(choice($.field_pattern, $.rest_pattern), ',')),
      optional(','),
      '}',
    )),

    field_pattern: $ => seq(
      field('name', $.field_identifier),
      optional(seq(':', field('pattern', $._pattern))),
    ),

    list_pattern: $ => seq(
      '[',
      optional(sep1(choice($._pattern, $.rest_pattern), ',')),
      ']',
    ),

    rest_pattern: $ => seq('..', optional($._pattern)),

    tuple_pattern: $ => seq(
      '(|',
      optional(sep1($._pattern, ',')),
      '|)',
    ),

    literal_pattern: $ => choice(
      $.int_literal,
      $.float_literal,
      $.bool_literal,
      $.char_literal,
      $.string_literal,
    ),

    typed_pattern: $ => prec(1, seq(
      field('pattern', choice($.binding_pattern, $.wildcard_pattern)),
      ':',
      field('type', $._type),
    )),

    // ── identifier roles (all spellings of `identifier`, distinct nodes) ─
    identifier: _ => /[a-zA-Z_][a-zA-Z0-9_]*/,
    module_identifier: $ => $.identifier,
    type_identifier: $ => $.identifier,
    effect_identifier: $ => $.identifier,
    variant_identifier: $ => $.identifier,
    field_identifier: $ => $.identifier,
    function_identifier: $ => $.identifier,
    parameter_identifier: $ => $.identifier,

    // ── literals & trivia ───────────────────────────────────────────────
    int_literal: _ => token(choice(/[0-9][0-9_]*/, /0x[0-9a-fA-F_]+/)),
    float_literal: _ => token(/[0-9][0-9_]*\.[0-9][0-9_]*/),
    bool_literal: _ => choice('true', 'false'),
    char_literal: _ => token(seq("'", choice(/[^'\\]/, /\\./), "'")),
    string_literal: $ => seq(
      '"',
      repeat(choice(
        token.immediate(prec(1, /[^"\\]+/)),
        $.escape_sequence,
      )),
      '"',
    ),
    escape_sequence: _ => token.immediate(/\\./),
    pattern_literal: _ => token(seq('`', /[^`]*/, '`')),

    doc_comment: _ => token(prec(1, seq('///', /[^\n]*/))),
    line_comment: _ => token(seq('//', /[^\n]*/)),
  },
});

function sep1(rule, separator) {
  return seq(rule, repeat(seq(separator, rule)));
}
