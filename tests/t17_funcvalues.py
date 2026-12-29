def clock():
    return 1000


def twice(f, x):
    return f(f(x))


def inc(x):
    return x + 1


class Box:
    def __init__(self, now):
        self.now = now or clock

    def read(self):
        return self.now()


print(twice(inc, 5))
print(Box(None).read())
g = inc
print(g(1))

n = None
print(n is None, g is not None)
print((1, "b") < (2, "a"), [1, 2] <= [1, 2], (1,) > (1, 0))
print(min([(2, "a"), (1, "b")]), max([3, 1, 2]), min(4, 2))
