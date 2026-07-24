(module_declaration "mod" @context name: (module_identifier) @name) @item
(config_block "config" @context) @item
(type_alias "type" @context name: (type_identifier) @name) @item
(newtype_declaration "newtype" @context name: (type_identifier) @name) @item
(record_declaration "record" @context name: (type_identifier) @name) @item
(data_declaration "data" @context name: (type_identifier) @name) @item
(trait_declaration "trait" @context name: (type_identifier) @name) @item
(effect_declaration "effect" @context name: (effect_identifier) @name) @item
(actor_declaration "actor" @context name: (type_identifier) @name) @item
(impl_block "impl" @context trait: (_) @name) @item
(operator_declaration "operator" @context symbol: (operator_symbol) @name) @item
(const_declaration "const" @context name: (const_identifier) @name) @item
(function "fn" @context name: (function_identifier) @name) @item
(state_declaration "let" @context pattern: (_) @name) @item
(test_block "test" @context) @item
