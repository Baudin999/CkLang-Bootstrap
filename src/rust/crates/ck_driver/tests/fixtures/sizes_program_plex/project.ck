mod Project

const name: String = "sizes_program_plex";
const deps: List<String> = [];

// The roster this fixture exists for: TWO instances of one actor and ONE of a
// second, so the placement's record-offset law has three fields to lay out and
// the report has to name each one's own offset (owner ruling #43).

config {
  instances: [
    (| Worker::Worker, 2 |),
    (| Logger::Logger, 1 |),
  ],
}
