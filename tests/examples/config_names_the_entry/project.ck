mod Project

const name: String = "config_names_the_entry";
const deps: List<String> = [];

config {
  main: Main::main,
  Log <- StdoutLog,
}
