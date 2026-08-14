// The roster this fixture exists for: TWO instances of one actor and ONE of a
// second, so the placement's record-offset law has three fields to lay out and
// the report has to name each one's own offset (owner ruling #43).

mod Program

const instances: List<Tuple<TypeRef, Int>> = [
  (| Worker::Worker, 2 |),
  (| Logger::Logger, 1 |)
];
