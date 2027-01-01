data Nat { Zero, Succ(pred: Nat) }
codata Stream { head: i64, tail: Stream }
codata Fun { apply(n: Nat): Stream }

def constant(value: i64): Stream {
    new { head => value, tail => constant(value) }
}

def fallback(value: i64): Fun {
    new { apply(_) => constant(value) }
}

def example(other: Fun): Fun {
    new {
        apply(Zero).head => 10,
        apply(Succ(Zero)).tail.head => 20,
        _ => other
    }
}

def main(): i64 {
    let object: Fun = example(fallback(30));
    println_i64(object.apply(Zero).head);
    println_i64(object.apply(Zero).tail.head);
    println_i64(object.apply(Succ(Zero)).head);
    println_i64(object.apply(Succ(Zero)).tail.head);
    println_i64(object.apply(Succ(Succ(Zero))).head);
    0
}