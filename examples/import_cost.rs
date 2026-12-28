use rmojo::{compile_source, CompiledProgram, Value};
use std::{hint::black_box, time::Instant};

fn sample(p: &CompiledProgram, n: u32) -> f64 {
    let t = Instant::now();
    for _ in 0..n {
        let v = p.call("probe", &[]).unwrap();
        assert_eq!(black_box(v), Value::Int(42));
    }
    t.elapsed().as_secs_f64() * 1e9 / f64::from(n)
}
fn main() {
    let body = "def probe():\n    return 42\n";
    let plain = compile_source(body).unwrap();
    let bound = compile_source(&format!("import rmem\n{body}")).unwrap();
    let mut delta = vec![];
    let mut a = vec![];
    let mut b = vec![];
    sample(&plain, 2000);
    sample(&bound, 2000);
    for i in 0..31 {
        let (x, y) = if i % 2 == 0 {
            (sample(&plain, 20000), sample(&bound, 20000))
        } else {
            let y = sample(&bound, 20000);
            (sample(&plain, 20000), y)
        };
        a.push(x);
        b.push(y);
        delta.push(y - x);
    }
    for v in [&mut a, &mut b, &mut delta] {
        v.sort_by(f64::total_cmp)
    }
    println!(
        "ns/call: plain {:.1}, import {:.1}, paired delta {:.1}, paired IQR [{:.1}, {:.1}]",
        a[15], b[15], delta[15], delta[7], delta[23]
    );
}
