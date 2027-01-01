data Nat { Zero, Succ(pred: Nat) }

// The earlier general clause takes priority over the later specific clause.
def choose(n: Nat): i64 {
    n.case {
        Succ(x) => 11,
        Succ(Zero) => 22,
        Zero => 33
    }
}

def main(): i64 {
    println_i64(choose(Succ(Zero)));
    println_i64(choose(Succ(Succ(Zero))));
    println_i64(choose(Zero));
    0
}