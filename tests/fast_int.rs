use rmojo::{compile_source, Limits, Value::Int};
const SRC: &str = "def total(n):\n    return kernel(n)\n\ndef kernel(n: int) -> int:\n    s = 0\n    for i in range(n):\n        s += i\n    return s\n";
#[test]
fn compare() {
    let p = compile_source(SRC).unwrap();
    for n in -2..100 {
        assert_eq!(p.call("total", &[Int(n)]).unwrap(), Int((0..n).sum()))
    }
    let mut lim = Limits {
        max_steps: 5,
        max_ms: None,
    };
    assert_eq!(p.call_limited("total", &[Int(5)], &lim).unwrap(), Int(10));
    assert!(p
        .call_limited("total", &[Int(6)], &lim)
        .unwrap_err()
        .contains("LimitError"));
    lim.max_steps = 4096;
    lim.max_ms = Some(0);
    assert!(p.call_limited("total", &[Int(4096)], &lim).is_err());
}
#[test]
fn fallback() {
    let p = compile_source("def twice(x):\n    return x + x\n").unwrap();
    assert_eq!(p.call("twice", &[Int(21)]).unwrap(), Int(42));
    let p = compile_source(&SRC.replace("range(n)", "range(1, n, 2)")).unwrap();
    assert_eq!(p.call("total", &[Int(8)]).unwrap(), Int(16));
    let p = compile_source(&SRC.replace("return s", "return s + i")).unwrap();
    assert_eq!(p.call("total", &[Int(5)]).unwrap(), Int(14));
    let p = compile_source(&SRC.replace("s = 0", "s = 9223372036854775807")).unwrap();
    assert!(p.call("total", &[Int(2)]).unwrap_err().contains("Overflow"));
}
#[test]
fn fold() {
    let p=compile_source("def f(x):\n    return inner(x)\n\ndef inner(x: int) -> int:\n    if x:\n        return 9223372036854775807 + 1\n    return (2 + 5) * 6\n").unwrap();
    assert_eq!(p.call("f", &[Int(0)]).unwrap(), Int(42));
    assert!(p.call("f", &[Int(1)]).is_err());
}
#[test]
fn measure() {
    let p = compile_source(SRC).unwrap();
    let mut times = vec![];
    for _ in 0..11 {
        let t = std::time::Instant::now();
        let result = p
            .call("total", &[Int(std::hint::black_box(1000000))])
            .unwrap();
        times.push(t.elapsed());
        assert_eq!(result, Int(499999500000));
    }
    times.sort();
    println!("median={:?}", times[5]);
}
