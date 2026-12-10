mod Main

// ANCHOR: hello
// The Hello actor answers a GET of /hello with a greeting.
actor Hello {
    let path: String = "/hello";

    fn get(r: Request) -> Unit {
        let response: Response = r.createResponse(HttpStatusCode::Ok, "Hello, world");
        response.send();
    }
}
// ANCHOR_END: hello

// ANCHOR: main
// The Supervisor serves the Hello actor until the transport closes: with no request on its standard input, at once.
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}
// ANCHOR_END: main
