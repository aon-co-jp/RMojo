use super::{compile_source, CompiledProgram, IVm, Limits, Value};
use std::cell::RefCell;

/// Reusable integer entry point for a trusted RMojo module.
/// Keep on one OS thread. Each call receives fresh locals and globals.
pub struct IntFunction {
    program: CompiledProgram,
    name: String,
    index: usize,
    arity: usize,
    scratch: RefCell<Vec<i64>>,
}

impl IntFunction {
    pub fn new(source: &str, name: &str, arity: usize) -> Result<Self, String> {
        if source.len() > 65536 || arity > 32 || name.len() > 128 {
            return Err("source or signature too large".into());
        }
        let program = compile_source(source)?;
        let index = *program.0.names.get(name).ok_or("unknown function")?;
        if program.0.funcs[index].nparams != arity {
            return Err("wrong arity".into());
        }
        Ok(Self {
            program,
            name: name.into(),
            index,
            arity,
            scratch: RefCell::new(Vec::with_capacity(64)),
        })
    }

    pub fn call(&self, args: &[i64]) -> Result<i64, String> {
        if args.len() != self.arity {
            return Err("wrong arity".into());
        }
        let p = &self.program.0;
        let fuel = 10_000_000;
        // A module with initializers must still execute them on every call.
        if p.main_body.is_empty() && p.ifuncs[self.index].is_some() {
            let mut stack = self.scratch.take();
            stack.clear();
            stack.extend_from_slice(args);
            let mut vm = IVm {
                funcs: &p.ifuncs,
                stack,
                depth: 0,
                fuel,
            };
            let result = vm.run(self.index, 0);
            self.scratch.replace(vm.stack);
            return result.map_err(|e| e.to_string());
        }
        let values = args.iter().copied().map(Value::Int).collect::<Vec<_>>();
        match self.program.call_limited(
            &self.name,
            &values,
            &Limits {
                max_steps: fuel,
                max_ms: None,
            },
        )? {
            Value::Int(n) => Ok(n),
            _ => Err("expected integer result".into()),
        }
    }
}
