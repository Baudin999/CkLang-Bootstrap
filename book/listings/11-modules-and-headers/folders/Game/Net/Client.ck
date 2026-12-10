mod Client

// Client stands in Game/Net, so its neighbour Socket is reached by its short name.
// The full path reaches the same module.
fn connect() -> Int = Socket::open() + Game::Net::Socket::open() + Socket::Buffer::size()
