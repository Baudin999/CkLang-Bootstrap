mod Project

const name: String = "boot_shell_answers_the_entrys_exit_code";
const deps: List<String> = [];

config {
  instances: [
    (| Worker::Worker, 1 |),
  ],
}
