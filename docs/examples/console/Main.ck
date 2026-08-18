mod Main

fn main() -> Int effect Console {
   let region = Alloc::os_acquire(4096::usize);
   let ctl    = Alloc::slice(region, 0::usize, 40::usize);
   let buf    = Alloc::slice(region, 64::usize, 256::usize);
   let out    = Alloc::slice(region, 320::usize, 256::usize);

   Console::line("what is your name?"::String);

   Stdio::prepare(ctl, 256, 64);
   Console::read_line(ctl, buf, out);
   let n = Stdio::last_len(ctl);

   Stdio::out("hello, "::String);
   Stdio::write_region(1::i64, out, match n > 0 { true -> n  false -> 0 });
   Stdio::newline(1::i64);

   Alloc::os_release(region);
   match n > 0 { true -> 0  false -> 1 }
}
