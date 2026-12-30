//! Exercise the Windows/macOS adapter against an in-process HIDAPI test double.
//! No USB hardware or host driver is used.
#![cfg(target_os = "linux")]

#[path = "../src/hidapi.rs"]
mod adapter;

use std::{
    ffi::{CStr, c_char, c_void},
    sync::atomic::{AtomicUsize, Ordering},
};

static CLOSED: AtomicUsize = AtomicUsize::new(0);

#[repr(C)]
struct Info {
    path: *const c_char,
}

// SAFETY: this test binary provides the only definitions of these HIDAPI
// symbols on Linux. Each function matches the corresponding C ABI.
#[unsafe(no_mangle)]
extern "C" fn hid_init() -> i32 {
    0
}

// SAFETY: return a single owned entry, released by hid_free_enumeration.
#[unsafe(no_mangle)]
extern "C" fn hid_enumerate(vendor: u16, product: u16) -> *mut Info {
    if (vendor, product) != (0x1430, 0x0150) {
        return std::ptr::null_mut();
    }
    Box::into_raw(Box::new(Info {
        path: c"portal".as_ptr(),
    }))
}

// SAFETY: symbol is used only by the test adapter.
#[unsafe(no_mangle)]
unsafe extern "C" fn hid_free_enumeration(list: *mut Info) {
    // SAFETY: the adapter releases exactly the pointer allocated by hid_enumerate.
    drop(unsafe { Box::from_raw(list) });
}

// SAFETY: symbol is used only by the test adapter.
#[unsafe(no_mangle)]
unsafe extern "C" fn hid_open_path(path: *const c_char) -> *mut c_void {
    // SAFETY: the adapter supplies a CString.
    if unsafe { CStr::from_ptr(path) } == c"portal" {
        std::ptr::dangling_mut()
    } else {
        std::ptr::null_mut()
    }
}

// SAFETY: the dummy handle is only counted, never dereferenced.
#[unsafe(no_mangle)]
extern "C" fn hid_close(_: *mut c_void) {
    CLOSED.fetch_add(1, Ordering::SeqCst);
}

// SAFETY: symbol is used only by the test adapter.
#[unsafe(no_mangle)]
unsafe extern "C" fn hid_send_output_report(_: *mut c_void, data: *const u8, n: usize) -> i32 {
    // SAFETY: the adapter passes the length of its report.
    let bytes = unsafe { std::slice::from_raw_parts(data, n) };
    if n == 33 && bytes[..4] == [0, b'Q', 0x10, 0] && bytes[4..].iter().all(|&b| b == 0) {
        33
    } else {
        -1
    }
}

// SAFETY: symbol is used only by the test adapter.
#[unsafe(no_mangle)]
unsafe extern "C" fn hid_read_timeout(_: *mut c_void, data: *mut u8, len: usize, ms: i32) -> i32 {
    if ms == 1 {
        return 0;
    }
    if len != 64 || ms != 750 {
        return -1;
    }
    // SAFETY: 64 writable bytes were supplied.
    unsafe { data.write(b'Q') };
    32
}

#[test]
fn discovery_control_report_timeout_and_drop() {
    assert!(adapter::Device::fake().transport().is_err());
    let mut device = adapter::detect().unwrap().transport().unwrap();
    device.send(&[b'Q', 0x10, 0]).unwrap();
    assert!(device.send(b"invalid").is_err());
    let mut buf = [0; 64];
    assert_eq!(device.receive(&mut buf, 750).unwrap(), 32);
    assert_eq!(buf[0], b'Q');
    assert_eq!(
        device.receive(&mut buf, 1).unwrap_err().kind(),
        std::io::ErrorKind::TimedOut
    );
    drop(device);
    assert_eq!(CLOSED.load(Ordering::SeqCst), 1);
}
