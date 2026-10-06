mod Project

const name: String = "init_measures_a_file";
const deps: List<String> = [];

config {
  init: Setup::measure,
}

record Sizes {
  bytes: Size,
}

// ═══ written by the build: do not edit below this fence ═══

const measured: Sizes = Sizes {
  bytes: 5,
};
