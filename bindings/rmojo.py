"""Native RMojo calls for trusted RMojo modules, on the creating thread."""
import ctypes as c
from pathlib import Path
import sys
import threading

_name = {"win32":"rmojo_ffi.dll","darwin":"librmojo_ffi.dylib"}.get(sys.platform,"librmojo_ffi.so")
_lib = c.CDLL(str(Path(__file__).resolve().parents[1] / "ffi" / "target" / "release" / _name))
_i = c.c_int64
_p = c.POINTER(_i)
_lib.rmojo_compile.argtypes = [c.c_char_p,c.c_size_t,c.c_char_p,c.c_size_t,c.c_size_t]
_lib.rmojo_compile.restype = c.c_uint64
_lib.rmojo_call.argtypes = [c.c_uint64,_p,c.c_size_t,_p]
_lib.rmojo_call.restype = c.c_int32
_lib.rmojo_free.argtypes = [c.c_uint64]
_lib.rmojo_free.restype = c.c_int32

class Function:
    def __init__(self, source, name, arity):
        if type(arity) is not int or not 0 <= arity <= 32:
            raise ValueError("invalid arity")
        src, fn = source.encode(), name.encode()
        self._owner = threading.current_thread()
        self._arity = arity
        self._id = _lib.rmojo_compile(src,len(src),fn,len(fn),arity)
        if not self._id:
            raise ValueError("RMojo compilation failed or handle limit reached")

    def _check(self):
        if threading.current_thread() is not self._owner or not self._id:
            raise RuntimeError("closed function or different thread")

    def __call__(self,*args):
        self._check()
        if len(args)!=self._arity or any(type(n) is not int or not -(1<<63)<=n<(1<<63) for n in args):
            raise ValueError("expected signed 64-bit arguments")
        out = _i()
        status = _lib.rmojo_call(self._id,(_i*len(args))(*args),len(args),c.byref(out))
        if status:
            raise RuntimeError(f"RMojo call failed ({status})")
        return out.value

    def close(self):
        if self._id:
            self._check()
            if _lib.rmojo_free(self._id):
                raise RuntimeError("invalid RMojo handle")
            self._id = 0

    def __enter__(self):
        self._check()
        return self

    def __exit__(self,*exc):
        self.close()
