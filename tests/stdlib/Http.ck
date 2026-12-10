// Http.ck — what a web actor speaks, and how the event loop hears it. A web actor is an actor with a field `path`, the
// one path it routes, and a verb, `fn get(r: Request)`, a receive fed by HTTP: a request for its path is a message to
// that receive, in the same slots and on the same event loop as every other message. The verb answers with
// `r.createResponse(HttpStatusCode::Ok, body)` and the response's `send`.
//
// Requests come in and responses go out through the effect `Transport`, whose provider, PipeTransport.ck, knows where
// they travel. The event loop knows only the file the transport hands it, which a `Listener` watches. For a config that
// lists a web actor, the compiler writes the impl of `Send` at `Response`, which answers through the transport, and a
// roster that keeps a `Listener`, asks it each round, routes each request the transport takes to the web actor whose
// path it names, answers one no actor routes as `unrouted`, and stops every web actor once the transport closes.

mod Http

// How a request asks: the one verb a web actor answers.
data Verb { | Get }

// How a response answers, each status by the name HTTP gives it.
data HttpStatusCode { | Ok | NotFound }

// A request: its verb and the path it names.
record Request { verb: Verb, path: String }

// A response: its status and its body.
record Response { status: HttpStatusCode, body: String }

// Where requests come from and responses go. `descriptor` is the file the event loop polls for requests; `take` reads
// the request that file holds once it is ready, or answers none once the transport closed; `answer` sends a response.
effect Transport {
   fn descriptor() -> Int
   fn take() -> Option<Request>
   fn answer(response: Response) -> Unit
}

// The responses a request is answered with: one it creates, `r.createResponse(HttpStatusCode::Ok, "hello")`, and the
// one for a request whose path no web actor routes, 404 with no body.
trait Respond<R> {
   fn createResponse(r: R, status: HttpStatusCode, body: String) -> Response
   fn unrouted(r: R) -> Response
}

impl Respond<Request> {
   fn createResponse(r: Request, status: HttpStatusCode, body: String) -> Response {
      Response { status: status, body: body }
   }

   fn unrouted(r: Request) -> Response = Response { status: HttpStatusCode::NotFound, body: "" }
}

// A response sent back to whoever asked: `response.send()`.
trait Send<R> {
   fn send(response: R) -> Unit
}

// The path web actor A routes: the value of its field `path`.
trait Routed<A> {
   fn path() -> String
}

// The epoll instance the event loop asks whether the transport has something to say, by its file descriptor, or -1
// for none.
record Listener { poller: Int }

// `listen` makes the epoll instance that watches `file` for a request or its close, or none when epoll cannot watch it,
// as a file that is not there. `ready` asks it, without waiting, whether the transport has something to say: a
// request, or that it closed. A listener of no instance watches no file, so its transport is closed, which it always
// has to say.
trait Listening<L> {
   fn listen(file: Int) -> L
   fn ready(listener: L) -> Bool
}

// EPOLLIN, the event of a file with bytes to read, or whose writer closed it.
const readable: u32 = 1;

impl Listening<Listener> {
   fn listen(file: Int) -> Listener {
      let poller: Int = Floor::epollCreate(0);
      let watched: Int = Floor::epollWatch(poller, file, EpollEvent { events: readable, low: 0, high: 0 });
      if watched < 0 {
         Listener { poller: -1 }
      } else {
         Listener { poller: poller }
      }
   }

   fn ready(listener: Listener) -> Bool {
      if listener.poller < 0 {
         true
      } else {
         let mut event: EpollEvent = EpollEvent { events: 0, low: 0, high: 0 };
         if Floor::epollWait(listener.poller, event, 0) == 0 {
            false
         } else {
            true
         }
      }
   }
}

// The number HTTP gives a status.
fn code(status: HttpStatusCode) -> Int {
   match status {
      | Ok => 200
      | NotFound => 404
   }
}
