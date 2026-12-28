from pathlib import Path
from rmojo import Function

src = (Path(__file__).resolve().parents[1]/"examples/math.rmojo").read_text()
with Function(src,"total",1) as total:
    assert total(10)==45
    assert total(1000000)==499999500000
    for bad in [1<<63, -1-(1<<63), True]:
        try: total(bad)
        except ValueError: pass
        else: raise AssertionError(bad)
try: total(3)
except RuntimeError: pass
else: raise AssertionError("closed")
for i in range(70):
    with Function("def add(a: int, b: int) -> int:\n    return a + b\n","add",2) as f:
        assert f(i,1)==i+1
with Function("def answer():\n    return 42\n","answer",0) as answer:
    assert answer()==42
print("Python native calls passed")
