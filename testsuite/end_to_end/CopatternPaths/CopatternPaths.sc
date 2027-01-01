codata Stream { head: i64, tail: Stream }

def constant(value: i64): Stream {
    new { head => value, tail => constant(value) }
}

def example(): Stream {
    new {
        head => 11,
        tail.head => 22,
        tail.tail.head => 33,
        tail.tail.tail => constant(44)
    }
}

def main(): i64 {
    let stream: Stream = example();
    println_i64(stream.head);
    println_i64(stream.tail.head);
    println_i64(stream.tail.tail.head);
    println_i64(stream.tail.tail.tail.head);
    println_i64(stream.tail.tail.tail.tail.head);
    0
}