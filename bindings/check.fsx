open System
open System.IO
open System.Runtime.InteropServices
open System.Text

[<DllImport("rmojo_ffi", CallingConvention=CallingConvention.Cdecl)>]
extern uint64 rmojo_compile(byte[] src, unativeint len, byte[] name, unativeint size, unativeint arity)
[<DllImport("rmojo_ffi", CallingConvention=CallingConvention.Cdecl)>]
extern int rmojo_call(uint64 handle, int64[] args, unativeint count, int64& result)
[<DllImport("rmojo_ffi", CallingConvention=CallingConvention.Cdecl)>]
extern int rmojo_free(uint64 handle)

let source = File.ReadAllBytes(Path.Combine(__SOURCE_DIRECTORY__, "../examples/math.rmojo"))
let name = Encoding.UTF8.GetBytes("total")
let handle = rmojo_compile(source, unativeint source.Length, name, unativeint name.Length, 1un)
if handle = 0UL then failwith "RMojo compile failed"
try
    for (n,expected) in [(10L,45L); (1000000L,499999500000L)] do
        let mutable result = 0L
        if rmojo_call(handle, [|n|], 1un, &result) <> 0 || result <> expected then failwith "RMojo call failed"
        printfn "%d" result
finally
    if rmojo_free(handle) <> 0 then failwith "RMojo release failed"
