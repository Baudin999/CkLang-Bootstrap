mod Probes

// Pure and boundary laws for the micro-LM. The full memory run is under Main;
// these tests pin the token grammar and margin target independently.
test fn cyclic_token_grammar() effect Assert {
  Assert::equal(Micro::target_of(0), 2, "a predicts c");
  Assert::equal(Micro::target_of(1), 0, "b predicts a");
  Assert::equal(Micro::target_of(2), 1, "c predicts b");
}

test fn token_grammar_is_a_three_cycle() effect Assert {
  Assert::equal(Micro::target_of(Micro::target_of(0)), 1, "two transitions from a reach b");
  Assert::equal(Micro::target_of(Micro::target_of(Micro::target_of(0))), 0, "three transitions return to a");
}
