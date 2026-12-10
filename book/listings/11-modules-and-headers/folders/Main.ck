mod Main

// connect is 10 + 1 for Socket::open, 11 for the full path to it, and 10 for the buffer: 32. The socket's base port is
// read through the full path of its header, 80. 32 + 80 is 112.
// returns: 112
fn main() -> Int = Game::Net::Client::connect() + Game::Net::Socket::base
