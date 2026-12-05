//! The native side of the standard library: `irrt_std` is a single
//! C-ABI entry point that dispatches on the `StdFn` discriminant
//! (the fixed table in `ir_hir::stdfn::ALL`). Semantics are shared
//! with the interpreters through `ir_hir::stdexec` — this module is
//! only the `Val`/refcount adapter.


use ir_hir::stdexec::{self, StdHost};
use ir_hir::StdFn;

use crate::{
    array_len, array_push, show, str_new, str_ref, val_clone, Val, TAG_ARRAY, TAG_FLOAT,
    TAG_INT, TAG_STR,
};



/// Adapt `Val` (tagged, refcounted heap objects) to `StdHost`.
pub struct RtHost;

impl StdHost for RtHost {
    type Val = Val;

    fn as_int(&self, v: &Val) -> Option<i64> {
        if v.tag == TAG_INT {
            Some(v.payload as i64)
        } else {
            None
        }
    }

    fn as_float(&self, v: &Val) -> Option<f64> {
        if v.tag == TAG_FLOAT {
            Some(f64::from_bits(v.payload))
        } else {
            None
        }
    }

    fn as_str(&self, v: &Val) -> Option<String> {
        if v.tag == TAG_STR {
            Some(str_ref(v.str_ptr()).to_string())
        } else {
            None
        }
    }

    fn as_array(&self, v: &Val) -> Option<Vec<Val>> {
        if v.tag == TAG_ARRAY {
            let a = v.payload as *mut crate::IrArray;
            let items = unsafe { (*a).body.vec.clone() };
            Some(items)
        } else {
            None
        }
    }

    fn array_len(&self, v: &Val) -> Option<i64> {
        if v.tag == TAG_ARRAY {
            let a = v.payload as *mut crate::IrArray;
            Some(array_len(a) as i64)
        } else {
            None
        }
    }

    fn array_push(&self, v: &Val, elem: Val) -> Result<(), String> {
        if v.tag == TAG_ARRAY {
            let a = v.payload as *mut crate::IrArray;
            array_push(a, val_clone(&elem));
            Ok(())
        } else {
            Err("not an array".to_string())
        }
    }

    fn array_remove(&self, v: &Val, i: i64) -> Result<Val, String> {
        if v.tag != TAG_ARRAY {
            return Err("not an array".to_string());
        }
        let a = v.payload as *mut crate::IrArray;
        let n = array_len(a) as i64;
        if !(1..=n).contains(&i) {
            return Err(format!(
                "index {i} is out of range (this array has {n} element(s))"
            ));
        }
        let old = crate::array_remove(a, (i - 1) as usize);
        Ok(old)
    }

    fn array_sort(&self, v: &Val) -> Result<(), String> {
        if v.tag != TAG_ARRAY {
            return Err("not an array".to_string());
        }
        let a = v.payload as *mut crate::IrArray;
        let mut xs = unsafe { (*a).body.vec.clone() };
        // stable insertion sort through the shared order
        for i in 1..xs.len() {
            let mut j = i;
            while j > 0
                && stdexec::std_cmp_vals(&RtHost, &xs[j - 1], &xs[j])?
                    == std::cmp::Ordering::Greater
            {
                xs.swap(j - 1, j);
                j -= 1;
            }
        }
        unsafe {
            (*a).body.vec = xs;
        }
        Ok(())
    }

    fn array_reverse(&self, v: &Val) -> Result<(), String> {
        if v.tag != TAG_ARRAY {
            return Err("not an array".to_string());
        }
        let a = v.payload as *mut crate::IrArray;
        unsafe {
            (*a).body.vec.reverse();
        }
        Ok(())
    }

    fn mk_int(&self, i: i64) -> Val {
        Val::int(i)
    }

    fn mk_float(&self, f: f64) -> Val {
        Val::float(f)
    }

    fn mk_str(&self, s: String) -> Val {
        let p = str_new(&s);
        Val {
            tag: TAG_STR,
            pad: [0; 7],
            payload: p as u64,
        }
    }

    fn mk_bool(&self, b: bool) -> Val {
        Val::bool_(b)
    }

    fn mk_nil(&self) -> Val {
        Val::nil()
    }

    fn mk_opt_int(&self, o: Option<i64>) -> Val {
        match o {
            Some(i) => Val::int(i),
            None => Val::nil(),
        }
    }

    fn mk_array(&self, items: Vec<Val>) -> Val {
        // build an IrArray holding clones (each +1 ref)
        let cloned: Vec<Val> = items.iter().map(val_clone).collect();
        let a = crate::array_from_vec(cloned);
        Val {
            tag: TAG_ARRAY,
            pad: [0; 7],
            payload: a as u64,
        }
    }

    fn show(&self, v: &Val) -> String {
        show(v)
    }

    fn val_eq(&self, a: &Val, b: &Val) -> bool {
        crate::val_deep_eq(a, b)
    }
}

/// One std call: `irrt_std(fn_discriminant, argv, argc, out, site)`.
/// argv values are borrowed; `out` receives the result (caller owns
/// any refs it carries). A failing call reports the runtime error and
/// exits, exactly like the interpreted tiers' panic path.
#[no_mangle]
pub extern "C" fn irrt_std(
    f: i32,
    argv: *const Val,
    argc: i64,
    out: *mut Val,
    site: u32,
) {
    let Some(f) = StdFn::from_discriminant(f) else {
        crate::rt_bad_op_panic("unknown std function", site);
    };
    let args: Vec<Val> = if argv.is_null() || argc <= 0 {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(argv, argc as usize).to_vec() }
    };
    match stdexec::call_std(&RtHost, f, &args) {
        Ok(v) => unsafe {
            *out = v;
        },
        Err(msg) => {
            crate::rt_std_panic(&f.full_name(), &msg, site);
        }
    }
}
