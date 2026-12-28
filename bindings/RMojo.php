<?php
declare(strict_types=1);

final class RMojo {
    private static ?FFI $lib = null;
    private int $handle = 0;
    private int $arity;
    private function __clone() {}
    public function __serialize(): array { throw new LogicException('Native handle'); }
    public function __unserialize(array $data): void { throw new LogicException('Native handle'); }

    private static function native(): FFI {
        if (PHP_INT_SIZE !== 8 || !extension_loaded('FFI')) {
            throw new RuntimeException('RMojo needs 64-bit PHP and FFI');
        }
        $lib = match (PHP_OS_FAMILY) {
            'Windows' => 'rmojo_ffi.dll',
            'Darwin' => 'librmojo_ffi.dylib',
            default => 'librmojo_ffi.so'
        };
        return self::$lib ??= FFI::cdef(
            'uint64_t rmojo_compile(const char*, size_t, const char*, size_t, size_t);
             int32_t rmojo_call(uint64_t, const int64_t*, size_t, int64_t*);
             int32_t rmojo_free(uint64_t);',
            dirname(__DIR__) . '/ffi/target/release/' . $lib);
    }

    public function __construct(string $source, string $name, int $arity) {
        if ($arity < 0 || $arity > 32 || $this->handle !== 0) {
            throw new InvalidArgumentException('Invalid arity or active handle');
        }
        $this->arity = $arity;
        $this->handle = self::native()->rmojo_compile($source, strlen($source), $name, strlen($name), $arity);
        if (!$this->handle) throw new InvalidArgumentException('RMojo compilation failed or cache full');
    }

    public static function loadFile(string $path, string $name, int $arity): self {
        $source = file_get_contents($path, false, null, 0, 65537);
        if ($source === false) throw new RuntimeException('Cannot read RMojo source');
        return new self($source, $name, $arity);
    }

    public static function call(string $source, string $name, mixed ...$args): int {
        $f = new self($source, $name, count($args));
        try { return $f(...$args); } finally { $f->close(); }
    }

    public function __invoke(mixed ...$args): int {
        if (!$this->handle) throw new LogicException('Closed RMojo handle');
        if (count($args) !== $this->arity || array_values($args) !== $args) {
            throw new InvalidArgumentException('Wrong argument count or named arguments');
        }
        $buf = FFI::new('int64_t[' . max(1, $this->arity) . ']');
        foreach ($args as $i => $v) {
            if (!is_int($v)) throw new InvalidArgumentException('Expected integer');
            $buf[$i] = $v;
        }
        $out = FFI::new('int64_t');
        $status = self::native()->rmojo_call($this->handle, $buf, $this->arity, FFI::addr($out));
        if ($status !== 0) throw new RuntimeException("RMojo call failed ($status)");
        return $out->cdata;
    }

    public function close(): void {
        if (!$this->handle) return;
        $status = self::native()->rmojo_free($this->handle);
        $this->handle = 0;
        if ($status !== 0) throw new RuntimeException('RMojo release failed');
    }
    public function __destruct() { if ($this->handle) self::native()->rmojo_free($this->handle); }
}
