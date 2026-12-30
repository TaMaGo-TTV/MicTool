//! DeepFilterNet 3 als kleine C-Schnittstelle für MicTool. Ändert sich etwas an den Funktionen,
//! muss `ABI` hier und in `src/deep.rs` steigen.

use deep_filter_rt::tract::DfTract;
use ndarray::{ArrayView2, ArrayViewMut2};
use std::panic::{AssertUnwindSafe, catch_unwind};

const N: usize = 480;

#[unsafe(no_mangle)]
pub extern "C" fn mictool_ki_abi() -> u32 {
    1
}

/// Null, wenn das Netz nicht geladen werden konnte. `delay` bekommt die Verzögerung in Samples.
///
/// # Safety
/// `delay` muss gültig sein.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mictool_ki_new(delay: *mut u32) -> *mut DfTract {
    match catch_unwind(DfTract::default) {
        Ok(net) if net.hop_size == N && net.ch == 1 => {
            unsafe { *delay = net.delay() as u32 };
            Box::into_raw(Box::new(net))
        }
        _ => std::ptr::null_mut(),
    }
}

/// # Safety
/// `net` muss von `mictool_ki_new` stammen.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mictool_ki_limit(net: *mut DfTract, db: f32) {
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe { (*net).set_atten_lim(db) }));
}

/// Verarbeitet 480 Samples (10 ms). 0 = hat geklappt.
///
/// # Safety
/// `net` muss von `mictool_ki_new` stammen, `inp` und `out` je 480 Werte lang sein.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mictool_ki_run(net: *mut DfTract, inp: *const f32, out: *mut f32) -> i32 {
    let r = catch_unwind(AssertUnwindSafe(|| unsafe {
        let i = ArrayView2::from_shape((1, N), std::slice::from_raw_parts(inp, N)).unwrap();
        let o = ArrayViewMut2::from_shape((1, N), std::slice::from_raw_parts_mut(out, N)).unwrap();
        (*net).process(i, o).is_ok()
    }));
    !matches!(r, Ok(true)) as i32
}

/// # Safety
/// `net` muss von `mictool_ki_new` stammen und darf danach nicht mehr benutzt werden.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mictool_ki_free(net: *mut DfTract) {
    let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(net) })));
}
