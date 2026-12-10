// Http.ck — what a web actor speaks, and how the event loop hears it. A web actor is an actor with a field `path`, the
// one path it routes, and a verb, `fn get(r: Request)`, a receive fed by HTTP: a request for its path is a message to
// that receive, in the same slots and on the same event loop as every other message. The verb answers with
// `r.createResponse(HttpStatusCode::Ok, body)` and the response's `send`.
//
// Requests come in and responses go out through the effect `Transport`, whose provider the config chooses; a test's run
// calls that provider's mock. The event loop knows only the file the transport hands it, which a `Listener` watches.
// Each round the listener hears the transport: a request goes to the web actor whose path it names, one no web actor
// routes is answered 404, one of an unknown verb 501, and once the transport closed every web actor stops. For a config
// that lists a web actor, the compiler writes only what is the project's own: the path each web actor routes, the impl
// of `Routing` at `Listed`, which knows the web actors, and a roster that keeps a `Listener`, listens as it starts and
// hears the transport as each round begins.

mod Http

// How a request asks: the one verb a web actor answers.
data Verb { | Get }

// How a response answers, each status by the name HTTP gives it: 404 Not Found is `PathNotFound`, since the bare
// `NotFound` is the stdlib's error of a missing file, which Files.ckh declares.
data HttpStatusCode { | Ok | PathNotFound | NotImplemented }

// A request: its verb and the path it names.
record Request { verb: Verb, path: String }

// A response: its status and its body.
record Response { status: HttpStatusCode, body: String }

// A request the transport read whole, of a verb it carries none of, which no web actor answers.
record UnknownVerb

// The end of the transport: its host closed it, and no request comes any more.
record TransportClosed

// Where requests come from and responses go. `descriptor` is the file the event loop polls for requests, or none for a
// transport of no file; `take` reads what that file holds once it is ready: a request, one of a verb it carries none
// of, or the end of the transport; `answer` sends a response.
effect Transport {
   fn descriptor() -> Option<Descriptor>
   fn take() -> Request or UnknownVerb or TransportClosed
   fn answer(response: Response) -> Unit
}

// The response a request is answered with, which it creates: `r.createResponse(HttpStatusCode::Ok, "hello")`.
trait Respond<R> {
   fn createResponse(r: R, status: HttpStatusCode, body: String) -> Response
}

impl Respond<Request> {
   fn createResponse(r: Request, status: HttpStatusCode, body: String) -> Response {
      Response { status: status, body: body }
   }
}

// A response sent back to whoever asked: `response.send()`.
trait Send<R> {
   fn send(response: R) -> Unit
}

// A response goes back through the transport.
impl Send<Response> {
   fn send(response: Response) effect Transport -> Unit = Transport::answer(response)
}

// The path web actor A routes: the value of its field `path`.
trait Routed<A> {
   fn path() -> String
}

// The routing table of the web actors a config lists, which the compiler writes at `Listed` for a config that lists one:
// `route` sends a request to the web actor whose path it names and answers whether one does, and `stop` stops every
// web actor.
trait Routing<L> {
   fn route(request: Request) -> Bool
   fn stop() -> Unit
}

// What the event loop hears the transport by: the epoll instance that watches its file, `poller`, which the listener
// holds for as long as the program runs; none for a transport of no file, or of one epoll cannot watch, as a regular
// file, which is always ready to read. The listener starts as `None` until the roster's start listens.
record Listener { poller: Option<Descriptor> }

// `listen` makes the listener of the file the transport hands the event loop. `hear` takes what the transport says once
// the listener finds it has something to say, as `ready` asks, and answers it or routes it through the routing table of
// R: a request, one of a verb the transport carries none of, or the end of the transport.
trait Listening<L> {
   fn listen() -> L
   fn hear<R>(listener: L, busy: Bool) -> Unit
}

// EPOLLIN, the event of a file with bytes to read, or whose writer closed it.
const readable: u32 = 1;

// EPOLL_CTL_ADD, the operation of epoll_ctl that adds a file to the files an instance watches.
const watch_added: Int = 1;

// EPERM, the error epoll_ctl answers for a file epoll cannot watch, as a regular file, which is always ready.
const not_pollable: Int = 1;

impl Listening<Listener> {
   fn listen() effect Transport -> Listener {
      match Transport::descriptor() {
         | Some(polled) => watching(polled)
         | None => unpolled()
      }
   }

   fn hear<R>(listener: Listener, busy: Bool) effect Transport -> Unit {
      if ready(listener, busy) {
         match Transport::take() {
            | request: Request => routed<R>(request)
            | UnknownVerb => Transport::answer(Response { status: HttpStatusCode::NotImplemented, body: "" })
            | TransportClosed => Routing<R>::stop()
         }
      } else {
      }
   }
}

// Sends `request` to the web actor of R whose path it names; one no web actor routes is answered 404 with no body.
fn routed<R>(request: Request) effect Transport -> Unit {
   if !Routing<R>::route(request) {
      Transport::answer(Response { status: HttpStatusCode::PathNotFound, body: "" })
   } else {
   }
}

// Whether the transport has something to say, a request or its end: at once while an actor has work for the next round,
// `busy`, and else once it does, so an idle event loop sleeps in the kernel until a request comes.
fn ready(listener: Listener, busy: Bool) -> Bool {
   match listener.poller {
   | Some(poller) => {
      let mut heard: List<EpollEvent, size: 1> = [];
      match Floor::epoll_wait(poller, heard, waiting(busy)) {
      | events: Int => events == 1
      | e: Errno => {
         MachineFailure::crashed("epoll_wait", e);
         false
      }
      }
   }
   | None => true
   }
}

// The listener of `file`: an epoll instance that watches it, or an unpolled one when epoll cannot. Any other failure of
// the kernel is the machine failing under the program, which crashes it.
fn watching(file: Descriptor) -> Listener {
   match Floor::epoll_create1(0) {
   | poller: Descriptor => watched(poller, file)
   | e: Errno => {
      MachineFailure::crashed("epoll_create1", e);
      unpolled()
   }
   }
}

// The listener of `file` that `poller` watches once epoll_ctl adds it, or an unpolled one when epoll cannot watch it.
fn watched(poller: Descriptor, file: Descriptor) -> Listener {
   match Floor::epoll_ctl(poller, watch_added, file, EpollEvent { events: readable, low: 0, high: 0 }) {
   | Unit => Listener { poller: Some(poller) }
   | e: Errno => {
      if e.number != not_pollable {
         MachineFailure::crashed("epoll_ctl", e);
      }
      unpolled()
   }
   }
}

// The listener of a transport no epoll instance watches, always ready.
fn unpolled() -> Listener = Listener { poller: None }

// The milliseconds `ready` waits: none while an actor has work, and as long as it takes, -1, while none has.
fn waiting(busy: Bool) -> Int {
   if busy {
      0
   } else {
      -1
   }
}

// The number HTTP gives a status.
fn code(status: HttpStatusCode) -> Int {
   match status {
      | Ok => 200
      | PathNotFound => 404
      | NotImplemented => 501
   }
}
