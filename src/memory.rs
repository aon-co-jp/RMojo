use super::{R, V};
use rmojo_memory as mem;
use std::collections::HashSet;

/// Scope the shared integer ABI to the current VM. Never accept another VM's handles.
#[derive(Default)]
pub(super) struct Handles(HashSet<i64>);

impl Drop for Handles {
    fn drop(&mut self) {
        for id in self.0.drain() {
            mem::rmem_free(id);
        }
    }
}

impl Handles {
    pub(super) fn call(&mut self, name: &str, args: &[V]) -> R<V> {
        use V::I;
        let owned = |id: &i64| self.0.contains(id);
        // ABI errors are returned unchanged. In particular, -1 is valid for memcmp.
        let result = match (name, args) {
            ("alloc", [I(n)]) => {
                let id = mem::rmem_alloc(*n);
                if id > 0 {
                    self.0.insert(id);
                }
                id
            }
            ("free", [I(id)]) if owned(id) => {
                let status = mem::rmem_free(*id);
                if status == 0 {
                    self.0.remove(id);
                }
                status
            }
            ("get", [I(id), I(i)]) if owned(id) => mem::rmem_get(*id, *i),
            ("memset", [I(id), I(i), I(v), I(n)]) if owned(id) => mem::rmem_memset(*id, *i, *v, *n),
            ("read_u32_le", [I(id), I(i)]) if owned(id) => mem::rmem_read_u32_le(*id, *i),
            ("write_u32_le", [I(id), I(i), I(v)]) if owned(id) => {
                mem::rmem_write_u32_le(*id, *i, *v)
            }
            ("memcpy" | "memmove" | "memcmp", [I(a), I(i), I(b), I(j), I(n)]) => {
                if !owned(a) || !owned(b) {
                    return Ok(I(-2));
                }
                match name {
                    "memcpy" => mem::rmem_memcpy(*a, *i, *b, *j, *n),
                    "memmove" => mem::rmem_memmove(*a, *i, *b, *j, *n),
                    _ => mem::rmem_memcmp(*a, *i, *b, *j, *n),
                }
            }
            ("free", [I(_)])
            | ("get" | "read_u32_le", [I(_), I(_)])
            | ("write_u32_le", [I(_), I(_), I(_)])
            | ("memset", [I(_), I(_), I(_), I(_)]) => -2,
            _ => return Err(format!("TypeError: invalid rmem.{name} call").into()),
        };
        Ok(I(result))
    }
}
