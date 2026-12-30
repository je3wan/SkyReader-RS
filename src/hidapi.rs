//! Native HID on Windows and macOS. Match the SET_REPORT transport
//! used by the Linux backend, including on portals with an audio OUT endpoint.
use std::{
    ffi::{CStr, CString, c_char, c_void},
    io, ptr,
    sync::Mutex,
};

type Handle = *mut c_void;
#[repr(C)]
struct DeviceInfo {
    // Only the stable first field of hid_device_info is accessed.
    path: *const c_char,
}

#[cfg_attr(not(target_os = "linux"), link(name = "hidapi"))]
unsafe extern "C" {
    fn hid_init() -> i32;
    fn hid_enumerate(vendor: u16, product: u16) -> *mut DeviceInfo;
    fn hid_free_enumeration(list: *mut DeviceInfo);
    fn hid_open_path(path: *const c_char) -> Handle;
    fn hid_close(device: Handle);
    fn hid_send_output_report(device: Handle, data: *const u8, len: usize) -> i32;
    fn hid_read_timeout(device: Handle, data: *mut u8, len: usize, ms: i32) -> i32;
}

// Discovery runs on the monitor and on transfer workers. Serialize
// HIDAPI's process-wide initialization and device manager access.
static MANAGER: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Device(CString);

pub(crate) fn detect() -> Option<Device> {
    let _guard = MANAGER.lock().ok()?;
    // SAFETY: enumeration returns a library-owned list. Copy the path
    // before freeing the entire list, even when the path is absent.
    unsafe {
        if hid_init() != 0 {
            return None;
        }
        let list = hid_enumerate(0x1430, 0x0150);
        if list.is_null() {
            return None;
        }
        let path = ptr::addr_of!((*list).path).read();
        let result = (!path.is_null()).then(|| Device(CStr::from_ptr(path).to_owned()));
        hid_free_enumeration(list);
        result
    }
}

impl Device {
    #[cfg(test)]
    pub fn fake() -> Self {
        Self(c"simulated".to_owned())
    }

    pub fn transport(&self) -> io::Result<Usb> {
        if detect().as_ref() != Some(self) {
            return Err(disconnected());
        }
        let _guard = MANAGER.lock().map_err(|_| disconnected())?;
        // SAFETY: this is a NUL-terminated copy of the enumerated path.
        let handle = unsafe { hid_open_path(self.0.as_ptr()) };
        if handle.is_null() {
            return Err(io::Error::other(
                "Cannot open the USB portal. Close other portal applications and reconnect it.",
            ));
        }
        Ok(Usb(handle))
    }
}

fn disconnected() -> io::Error {
    io::Error::new(
        io::ErrorKind::NotConnected,
        "Portal disconnected or unavailable.",
    )
}

pub(crate) struct Usb(Handle);
impl Usb {
    pub fn send(&mut self, command: &[u8]) -> io::Result<()> {
        // HIDAPI requires a leading zero for unnumbered reports.
        let mut report = [0; 33];
        report[1..][..command.len()].copy_from_slice(command);
        // SAFETY: live handle and a complete report, consumed synchronously.
        let n = unsafe { hid_send_output_report(self.0, report.as_ptr(), report.len()) };
        if n != report.len() as i32 {
            return Err(io::Error::other("Portal rejected the HID output report."));
        }
        Ok(())
    }

    pub fn receive(&mut self, report: &mut [u8; 64], timeout: u32) -> io::Result<usize> {
        // SAFETY: HIDAPI can fill at most report.len() bytes before returning.
        let n = unsafe {
            hid_read_timeout(
                self.0,
                report.as_mut_ptr(),
                report.len(),
                timeout.min(i32::MAX as u32) as i32,
            )
        };
        match n {
            0 => Err(io::ErrorKind::TimedOut.into()),
            1.. => Ok(n as usize),
            _ => Err(disconnected()),
        }
    }
}
impl Drop for Usb {
    fn drop(&mut self) {
        // SAFETY: the unique handle is closed once on its opening thread.
        unsafe { hid_close(self.0) }
    }
}
