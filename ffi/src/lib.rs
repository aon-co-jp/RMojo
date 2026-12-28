//! Rust native ABI boundary. Handles are local to the creating OS thread.
use rmojo::IntFunction;
use std::{
    cell::RefCell,
    collections::HashMap,
    panic::catch_unwind,
    sync::atomic::{AtomicU64, Ordering},
};
thread_local! {static CACHE:RefCell<HashMap<u64,IntFunction>>=RefCell::new(HashMap::new());}
static NEXT: AtomicU64 = AtomicU64::new(1);
/// # Safety
/// Both input pointers must reference readable buffers of the given byte lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rmojo_compile(
    src: *const u8,
    len: usize,
    name: *const u8,
    n: usize,
    arity: usize,
) -> u64 {
    if src.is_null() || name.is_null() || len > 65536 || n > 128 || arity > 32 {
        return 0;
    }
    catch_unwind(|| {
        // SAFETY: caller provides live input buffers for the duration of this call.
        let (src, name) = unsafe {
            (
                std::slice::from_raw_parts(src, len),
                std::slice::from_raw_parts(name, n),
            )
        };
        let f = IntFunction::new(
            std::str::from_utf8(src).ok()?,
            std::str::from_utf8(name).ok()?,
            arity,
        )
        .ok()?;
        CACHE.with(|c| {
            let mut map = c.borrow_mut();
            if map.len() >= 64 {
                return None;
            }
            let id = NEXT
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |x| x.checked_add(1))
                .ok()?;
            map.insert(id, f);
            Some(id)
        })
    })
    .ok()
    .flatten()
    .unwrap_or(0)
}
/// # Safety
/// args must point to n initialized, aligned i64 values (or null for zero).
/// out must point to writable aligned i64 memory distinct from args.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rmojo_call(id: u64, args: *const i64, n: usize, out: *mut i64) -> i32 {
    if n > 32
        || out.is_null()
        || !out.is_aligned()
        || (n != 0 && (args.is_null() || !args.is_aligned()))
    {
        return 1;
    }
    catch_unwind(|| {
        CACHE.with(|c| {
            let map = c.borrow();
            let Some(f) = map.get(&id) else { return 2 };
            // SAFETY: numeric buffer lifetime and size are guaranteed by the caller.
            let args = if n == 0 {
                &[]
            } else {
                unsafe { std::slice::from_raw_parts(args, n) }
            };
            match f.call(args) {
                Ok(v) => {
                    // SAFETY: caller provides one aligned writable output.
                    unsafe { out.write(v) };
                    0
                }
                Err(_) => 3,
            }
        })
    })
    .unwrap_or(4)
}
#[unsafe(no_mangle)]
pub extern "C" fn rmojo_free(id: u64) -> i32 {
    catch_unwind(|| {
        CACHE.with(|c| {
            if c.borrow_mut().remove(&id).is_some() {
                0
            } else {
                2
            }
        })
    })
    .unwrap_or(4)
}
