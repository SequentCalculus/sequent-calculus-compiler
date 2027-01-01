data Nat { Zero, Succ(pred: Nat) }
codata Stream { head: i64, tail: Stream }
codata Fun { apply(n: Nat): Stream }

def constant(value: i64): Stream {
    new { head => value, tail => constant(value) }
}

def example(rest: Stream): Fun {
    new {
        apply(Zero).tail.head => 11,
        apply(Zero).head => 10,
        apply(Succ(Zero)).head => 20,
        apply(_) => rest
    }
}

def main(): i64 {
    let object: Fun = example(constant(30));
    println_i64(object.apply(Zero).head);
    println_i64(object.apply(Zero).tail.head);
    println_i64(object.apply(Zero).tail.tail.head);
    println_i64(object.apply(Succ(Zero)).head);
    println_i64(object.apply(Succ(Zero)).tail.head);
    println_i64(object.apply(Succ(Succ(Zero))).head);
    0
}