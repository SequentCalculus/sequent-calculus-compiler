data Nat { Zero, Succ(pred: Nat) }
data Pair { Pair(left: Nat, right: Nat) }

def choose(p: Pair, fallback: i64): i64 {
    p.case {
        Pair(Succ(Zero), Zero) => 10,
        Pair(Succ(x), Succ(y)) => 20,
        Pair(Zero, _) => 30,
        _ => fallback
    }
}

def main(): i64 {
    println_i64(choose(Pair(Succ(Zero), Zero), 91));
    println_i64(choose(Pair(Succ(Zero), Succ(Zero)), 92));
    println_i64(choose(Pair(Succ(Succ(Zero)), Succ(Zero)), 93));
    println_i64(choose(Pair(Zero, Succ(Zero)), 94));
    println_i64(choose(Pair(Succ(Succ(Zero)), Zero), 95));
    0
}