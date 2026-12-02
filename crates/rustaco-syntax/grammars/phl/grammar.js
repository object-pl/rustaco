/// <references types="tree-sitter-cli/dsl" />
// @ts-check
//
// Tree-sitter grammar for Phenome Language (PHL 0.1): .phl maps, .phsim scenarios,
// .phd diagrams and .phproj projects. Line-oriented, so the grammar is a flat list of
// items; blocks close on `end`. It is forgiving on purpose: this grammar colours, the
// compiler checks.

const ID = /[\p{L}_][\p{L}\p{N}_\-]*/;

module.exports = grammar({
  name: 'phl',

  extras: $ => [/\s+/, $.comment],

  word: $ => $.identifier,

  // The grammar is forgiving on purpose: a type name and a term are both identifiers
  // and the context decides; the GLR parser resolves, the colouring survives.
  conflicts: $ => [
    [$._type_name, $._path, $.share, $._term],
    [$._path, $.share, $._term],
    [$.setting, $._term],
    [$.line, $._term],
    [$.share, $._path],
    [$.share, $._type_name],
    [$._type_name, $._term],
    [$._path],
    [$.pattern],
    [$.line],
    [$.setting],
    [$._bracket],
    [$.actor_declaration],
    [$.can_declaration],
    [$.token_declaration],
    [$.use],
    [$.code_block],
    [$.diagram_declaration],
    [$.match_clause],
    [$.state_value],
    [$._literal, $.line],
    [$._literal, $.setting],
    [$.share, $._term],
    [$._type_name, $.share],
    [$._path, $._term],
    [$._path, $.pattern],
    [$._path, $.line],
  ],

  rules: {
    source_file: $ => repeat($._item),

    _item: $ => choice(
      $.use,
      $.token_declaration,
      $.token_extension,
      $.actor_declaration,
      $.can_declaration,
      $.diagram_declaration,
      $.scenario_declaration,
      $.calendar_declaration,
      $.remove_statement,
      $.add_statement,
      $.code_block,
      $.code_reference,
      $.setting,
      $.share,
      $.end,
      $.line,
    ),

    // ---- comments and tags --------------------------------------------------

    // '#' then a space or the end of the line; '#name' (no space) is a tag. The tag
    // wins on a longer match, so a bare '#' here cannot steal one.
    comment: $ => token(seq('#', choice(seq(/[ \t]/, /[^\n]*/), ''))),

    tag: $ => token(seq('#', /[^\p{Nd}\s][^\s]*/)),

    // ---- lexical ------------------------------------------------------------

    identifier: $ => ID,

    string: $ => token(choice(/"[^"]*"/, /'[^']*'/)),

    regex: $ => token(seq('/', /(\.|[^\/\\\n])*/, '/', /[a-zA-Z]*/)),

    number: $ => token(/-?\d+(\.\d+)?/),

    duration: $ => token(/-?\d+(\.\d+)?(min|h|d|w|s)/),

    percent: $ => token(/-?\d+(\.\d+)?%/),

    datetime: $ => token(/\d{4}-\d{2}-\d{2}([T ]\d{1,2}:\d{2}(:\d{2}(\.\d+)?)?)?/),

    time: $ => token(/\d{1,2}:\d{2}(:\d{2})?(-\d{1,2}:\d{2}(:\d{2})?)?/),

    bool: $ => choice('true', 'false'),

    _literal: $ => choice($.string, $.number, $.duration, $.percent, $.datetime, $.time, $.bool, $.regex),

    // Library::name or a dotted path of actors and cans.
    qualified_name: $ => token(seq(ID, repeat(seq('.', ID)), '::', ID)),

    // A name before `[` is the token of a pattern, not a loose term; the higher
    // precedence makes the parser prefer that reading when both are possible.
    // Built-in type keywords are names too: `token oferta: text` must capture the type.
    _type_name: $ => prec(2, choice(
      $.identifier,
      $.qualified_name,
      'text', 'int', 'number', 'bool', 'date', 'datetime', 'duration',
    )),

    // ---- declarations -------------------------------------------------------

    use: $ => seq(
      'use',
      field('library', $._type_name),
      optional(seq(':', commaSep1($._import))),
    ),

    _import: $ => seq($.identifier, optional(seq('as', $.identifier))),

    token_declaration: $ => seq(
      optional('abstract'),
      'token',
      field('name', $.identifier),
      optional(seq(':', field('type', $._type_name))),
      optional(seq('of', field('of', $._type_name))),
      optional(seq('ref', $.string)),
    ),

    token_extension: $ => seq('extend', 'token', field('name', $.identifier)),

    actor_declaration: $ => seq(
      optional($._actor_modifier),
      'actor',
      field('name', $.identifier),
      optional(field('label', $.string)),
      optional(seq(':', field('type', $._type_name))),
      optional(seq('*', field('instances', $.number))),
      repeat($.tag),
      optional(seq('ref', $.string)),
      optional(seq('record', $.string)),
    ),

    _actor_modifier: $ => choice(
      'abstract',
      'extend',
      seq('replace', optional('abstract')),
      seq('extend', 'abstract'),
    ),

    can_declaration: $ => seq(
      'can',
      field('name', $.identifier),
      optional(field('label', $.string)),
      optional(seq(':', $._terms)),
    ),

    diagram_declaration: $ => seq('diagram', field('name', $.identifier), optional(field('title', $.string))),

    scenario_declaration: $ => seq('scenario', field('name', $.identifier)),

    calendar_declaration: $ => 'calendar',

    remove_statement: $ => seq('remove', choice('actor', 'token', 'can'), $._path),

    add_statement: $ => seq('add', $._path),

    _path: $ => seq($.identifier, repeat(seq('.', $.identifier))),

    code_reference: $ => seq('code', $.string),

    // The header of an inline code block. Its raw lines and its `end` are read as
    // ordinary items: the grammar colours, it does not judge the C# inside.
    code_block: $ => seq('code', choice('python', 'csharp')),

    // ---- members -------------------------------------------------------------

    // A scenario setting: `horizon 8w`, `set cena = 2..5..9`, `takes 1d..3d`,
    // `on every 5min`, ...
    setting: $ => seq(
      $._setting_keyword,
      repeat1($._term),
      optional(seq(':', repeat1($._term))),
    ),

    _setting_keyword: $ => choice(
      'horizon', 'warmup', 'seed', 'work-hours', 'work-days',
      'every', 'takes', 'batch', 'route', 'initial', 'capacity',
      'on', 'stopwatch', 'set',
    ),

    // The share of an alternative line in a scenario: `oferta[przyjeta]: 45%`,
    // `terminate: 10%`, `wyslij: 30%`.
    share: $ => seq(
      choice($.pattern, 'terminate', $.identifier),
      ':',
      $._literal,
    ),

    end: $ => 'end',

    // The catch-all: an automaton line, a can line, a named line, a bare pattern.
    line: $ => seq(repeat1($._term), optional($.string)),

    _terms: $ => repeat1($._term),

    _term: $ => choice(
      // Everything in brackets is one pattern node; a bare `[sprawna]` is a pattern
      // without a token name. This keeps `oferta[szkic]` from parsing as an
      // identifier followed by a stray own-state, so the queries can tell the
      // token from its states.
      $.pattern,
      $.match_clause,
      'start',
      'terminate',
      'many',
      'any',
      'not',
      'each',
      'per',
      'xor',
      'and',
      'or',
      'self',
      'like',
      'text',
      'int',
      'number',
      'bool',
      'date',
      'datetime',
      'duration',
      '+',
      '->',
      '..',
      ':',
      '?',
      choice('=', '!=', '<', '<=', '>', '>='),
      $._literal,
      $.qualified_name,
      $._path,
      $.identifier,
    ),

    // token[state values] with an optional address: actor.can.token[state]. The
    // bracket is required; without a token name it is the actor's own state.
    pattern: $ => seq(
      optional(seq($._path, '.')),
      optional(field('token', $._type_name)),
      '[',
      optional($._bracket),
      ']',
    ),

    _bracket: $ => repeat1(choice(
      $.state_value,
      $.field_comparison,
      'and', 'or', 'xor', 'not',
      '(', ')', ',',
      $._literal,
    )),

    // a state, possibly qualified: `property.value` or a bare `value`
    state_value: $ => seq(optional(seq($.identifier, '.')), $.identifier),

    // a field compared with a literal: `cena_netto > 10000`, `typ = "audyt"`
    field_comparison: $ => seq(
      $._path,
      choice('=', '!=', '<', '<=', '>', '>='),
      $._literal,
    ),

    match_clause: $ => seq('match', $._path, optional(seq(choice('=', '!='), 'self'))),
  },
});

/** @param {import('tree-sitter-cli/dsl').Rule} rule */
function commaSep1(rule) {
  return seq(rule, repeat(seq(',', rule)));
}
