// MachineFailure.ck — the machine failing under the program, which crashes it: a line on standard error that names
// the syscall the kernel failed and the error number it answered, then the process ended with the status of a crash.
// A write of the line the kernel fails or cuts short is not made again: the process ends all the same.

mod MachineFailure

// The status a crash ends the process with, as a raise's does.
const crash_status: Int = 101;

fn crashed(syscall: String, e: Errno) -> Unit {
   let mut line: String<192> = "the machine failed under the program: the kernel failed ";
   match line.append(syscall) {
   | Unit => {}
   | CollectionFull => {}
   }
   match line.append(" with error number ") {
   | Unit => {}
   | CollectionFull => {}
   }
   match line.append(e.number.show()) {
   | Unit => {}
   | CollectionFull => {}
   }
   match line.append([10]) {
   | Unit => {}
   | CollectionFull => {}
   }
   match Floor::write(Floor::standardError, line) {
   | Int => {}
   | Errno => {}
   }
   match Floor::exit_group(crash_status) {
   | Unit => {}
   | Errno => {}
   }
}
