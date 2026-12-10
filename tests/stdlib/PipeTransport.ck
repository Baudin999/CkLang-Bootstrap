// PipeTransport.ck — the provider of `Transport` every program has: requests come in on stdin and responses go out on
// stdout, each as a record of fixed bytes, from and to the host that owns the socket and speaks HTTP. A request is 66
// bytes: its verb, 0 for GET, the bytes of its path, and those bytes, padded to 64 with zeros. A response is 67 bytes:
// its status, low byte first, the bytes of its body, and those bytes, padded to 64 with zeros. The host writes each
// request in one write, which a pipe delivers whole, so the event loop reads one whole once epoll finds stdin ready:
// each read asks the kernel for the record's bytes still to come, and never for a byte of the next record.
// The transport closes when its host closes stdin. A test's run calls its mock instead, which hands the event loop no
// file and answers that the transport closed.

mod PipeTransport provides Transport

mock {
   fn descriptor() -> Option<Descriptor> = None

   fn take() -> Request or UnknownVerb or TransportClosed = TransportClosed

   fn answer(response: Response) -> Unit {
   }
}

// The bytes of a request: its verb, its path's length and its path's 64 bytes.
const request_bytes: Int = 66;

// The bytes of a response: its status's two, its body's length and its body's 64 bytes.
const response_bytes: Int = 67;

// The bytes a path or a body takes in a record, a `String`'s 64.
const text_bytes: Int = 64;

fn descriptor() -> Option<Descriptor> = Some(Floor::standardInput)

// What the next record holds: a request, or `UnknownVerb` for one of a verb this transport carries none of. Fewer
// bytes than a record mean the host closed stdin: at a record's start, where no byte comes, or within one, whose rest
// never comes, so no later record could be read in step; either way the transport closed.
fn take() -> Request or UnknownVerb or TransportClosed {
   let mut bytes: List<byte, request_bytes> = [];
   let mut more: Bool = true;
   while<request_bytes> more && bytes.pos() < request_bytes {
      match Floor::read(Floor::standardInput, bytes) {
      | count: Int => mut more with count > 0
      | Errno => mut more with false
      }
   }

   if bytes.pos() == request_bytes {
      parsed(bytes)::<Request or UnknownVerb or TransportClosed>
   } else {
      TransportClosed
   }
}

// The request a record holds, or `UnknownVerb` when its verb is none this transport carries.
fn parsed(bytes: List<byte, size: request_bytes>) -> Request or UnknownVerb {
   let length: Int = byteAt(bytes, 1)::<Int>;
   let mut path: String = [];
   for (each, at) in bytes {
      if at::<Int> >= 2 && at::<Int> < length + 2 {
         match path.append([each]) {
         | Unit => {}
         | CollectionFull => {}
         }
      }
   }

   if byteAt(bytes, 0)::<Int> == 0 {
      Request { verb: Verb::Get, path: path }
   } else {
      UnknownVerb
   }
}

// The byte in slot `at` of a record.
fn byteAt(bytes: List<byte, size: request_bytes>, at: Int) -> byte {
   match bytes[at] {
   | Some(value) => value
   | None => 0
   }
}

fn answer(response: Response) -> Unit {
   let code: Int = Http::code(response.status);
   let length: Int = response.body.pos();
   let mut written: List<byte, response_bytes> = [];
   match written.append([(code rem 256)::<byte>, (code / 256)::<byte>, length::<byte>]) {
   | Unit => {}
   | CollectionFull => {}
   }
   match written.append(response.body) {
   | Unit => {}
   | CollectionFull => {}
   }
   for at in text_bytes {
      if at::<Int> >= length {
         match written.append([0]) {
         | Unit => {}
         | CollectionFull => {}
         }
      }
   }
   match Floor::write(Floor::standardOutput, written) {
   | Int => {}
   | Errno => {}
   }
}
