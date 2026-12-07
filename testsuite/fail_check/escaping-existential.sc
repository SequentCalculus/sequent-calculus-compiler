data Ex { Pack[B+](x: B) }

def unpack(e: Ex): i64 {
    let y = e.case { Pack[C](x) => x };
    0
}

def main(): i64 { unpack(Pack(5)) }
