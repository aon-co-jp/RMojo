use rmojo::{compile_source, rmem, Value};
fn check(body: &str) -> Result<Value, String> {
    let src = format!(
        "import rmem as m\ndef check():\n    {}",
        body.replace('\n', "\n    ")
    );
    compile_source(&src)?.call("check", &[])
}
#[test]
fn transfer() {
    assert_eq!(check("a=m.alloc(8)\nb=m.alloc(8)\nm.write_u32_le(a,0,305419896)\nm.memcpy(b,0,a,0,4)\nm.memmove(b,1,b,0,4)\nreturn m.read_u32_le(b,1)").unwrap(),Value::Int(305419896));
    assert_eq!(
        check("a=m.alloc(2)\nb=m.alloc(2)\nm.memset(b,0,65,2)\nreturn m.memcmp(a,0,b,0,2)")
            .unwrap(),
        Value::Int(-1)
    );
}
#[test]
fn limits() {
    for (body, code) in [
        ("return m.alloc(20000001)", -5),
        ("a=m.alloc(1)\nreturn m.get(a,1)", -3),
        ("a=m.alloc(4)\nreturn m.memcpy(a,1,a,0,3)", -4),
        ("a=m.alloc(4)\nm.free(a)\nreturn m.free(a)", -2),
        ("a=m.alloc(4)\nm.free(a)\nreturn m.get(a,0)", -2),
    ] {
        assert_eq!(check(body).unwrap(), Value::Int(code));
    }
    assert!(check("return m.alloc('oops')").is_err());
}
#[test]
fn isolation() {
    let foreign = rmem::rmem_alloc(4);
    assert!(foreign > 0);
    assert_eq!(
        check(&format!("return m.free({foreign})")).unwrap(),
        Value::Int(-2)
    );
    assert_eq!(rmem::rmem_free(foreign), 0);
    let Value::Int(id) = check("return m.alloc(8)").unwrap() else {
        panic!()
    };
    assert!(id > 0);
    assert_eq!(rmem::rmem_get(id, 0), -2);
}
