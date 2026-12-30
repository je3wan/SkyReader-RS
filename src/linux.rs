//! Linux USB transport for the unnumbered 32-byte HID reports on interface 0.
use std::{ffi::c_void, fs::File, io, os::fd::AsRawFd, ptr};

type Handle = *mut c_void;
#[link(name = "usb-1.0")]
unsafe extern "C" {
    fn libusb_init(ctx: *mut Handle) -> i32;
    fn libusb_exit(ctx: Handle);
    fn libusb_wrap_sys_device(ctx: Handle, fd: isize, dev: *mut Handle) -> i32;
    fn libusb_set_auto_detach_kernel_driver(dev: Handle, enable: i32) -> i32;
    fn libusb_claim_interface(dev: Handle, interface: i32) -> i32;
    fn libusb_release_interface(dev: Handle, interface: i32) -> i32;
    fn libusb_close(dev: Handle);
    fn libusb_control_transfer(
        dev: Handle,
        request_type: u8,
        request: u8,
        value: u16,
        index: u16,
        data: *mut u8,
        len: u16,
        timeout: u32,
    ) -> i32;
    fn libusb_interrupt_transfer(
        dev: Handle,
        endpoint: u8,
        data: *mut u8,
        len: i32,
        transferred: *mut i32,
        timeout: u32,
    ) -> i32;
}

fn check(code: i32) -> io::Result<()> {
    match code {
        0.. => Ok(()),
        -3 => Err(io::Error::other(
            "USB access denied. Run make portal-access and reconnect the portal.",
        )),
        -4 => Err(io::Error::other("Portal disconnected.")),
        -6 => Err(io::Error::other(
            "Portal busy. Close other programs using it.",
        )),
        -7 => Err(io::ErrorKind::TimedOut.into()),
        _ => Err(io::Error::other(format!(
            "Portal USB transfer failed (libusb {code})."
        ))),
    }
}

pub(crate) struct Usb {
    context: Handle,
    device: Handle,
    claimed: bool,
    // libusb borrows the descriptor through libusb_close.
    _file: File,
}
impl Usb {
    pub fn open(file: File) -> io::Result<Self> {
        let mut context = ptr::null_mut();
        // SAFETY: libusb initializes the context out-pointer on success.
        check(unsafe { libusb_init(&mut context) })?;
        let mut usb = Self {
            context,
            device: ptr::null_mut(),
            claimed: false,
            _file: file,
        };
        let mut device = ptr::null_mut();
        // SAFETY: the open USB descriptor and context remain owned by usb.
        unsafe {
            check(libusb_wrap_sys_device(
                context,
                usb._file.as_raw_fd() as isize,
                &mut device,
            ))?;
            usb.device = device;
            check(libusb_set_auto_detach_kernel_driver(device, 1))?;
            check(libusb_claim_interface(device, 0))?;
        }
        usb.claimed = true;
        Ok(usb)
    }

    pub fn send(&mut self, command: &[u8]) -> io::Result<()> {
        let mut report = [0; 32];
        report[..command.len()].copy_from_slice(command);
        // HID SET_REPORT, output report ID 0. No hidraw report-number prefix.
        // SAFETY: interface 0 is claimed and the full buffer lives through the synchronous transfer.
        let n = unsafe {
            libusb_control_transfer(
                self.device,
                0x21,
                9,
                0x0200,
                0,
                report.as_mut_ptr(),
                32,
                1000,
            )
        };
        check(n)?;
        if n != 32 {
            return Err(io::Error::other("Incomplete portal control transfer."));
        }
        Ok(())
    }

    pub fn receive(&mut self, report: &mut [u8; 64], timeout: u32) -> io::Result<usize> {
        let mut n = 0;
        // SAFETY: endpoint 0x81 has a maximum packet size of 64. Both
        // output pointers remain valid for this synchronous call.
        check(unsafe {
            libusb_interrupt_transfer(self.device, 0x81, report.as_mut_ptr(), 64, &mut n, timeout)
        })?;
        Ok(n as usize)
    }
}
impl Drop for Usb {
    fn drop(&mut self) {
        // SAFETY: release only acquired resources, before closing the backing fd.
        unsafe {
            if self.claimed {
                libusb_release_interface(self.device, 0);
            }
            if !self.device.is_null() {
                libusb_close(self.device);
            }
            libusb_exit(self.context);
        }
    }
}
use std::{fs, os::unix::fs::MetadataExt, path::PathBuf};
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Device {
    path: PathBuf,
    inode: u64,
}

pub(crate) fn detect() -> Option<Device> {
    fs::read_dir("/sys/bus/usb/devices")
        .ok()?
        .flatten()
        .find_map(|entry| {
            let base = entry.path();
            let attr = |name: &str| {
                fs::read_to_string(base.join(name))
                    .ok()?
                    .trim()
                    .parse::<u16>()
                    .ok()
            };
            if fs::read_to_string(base.join("idVendor")).ok()?.trim() != "1430"
                || fs::read_to_string(base.join("idProduct")).ok()?.trim() != "0150"
            {
                return None;
            }
            let bus = attr("busnum")?;
            let address = attr("devnum")?;
            let path = PathBuf::from(format!("/dev/bus/usb/{bus:03}/{address:03}"));
            let inode = fs::metadata(&path).ok()?.ino();
            Some(Device { path, inode })
        })
}

impl Device {
    #[cfg(test)]
    pub fn fake() -> Self {
        Self {
            path: PathBuf::new(),
            inode: 0,
        }
    }

    pub fn transport(&self) -> io::Result<Usb> {
        let file = File::options()
            .read(true)
            .write(true)
            .open(&self.path)
            .map_err(|e| {
                io::Error::new(
                    e.kind(),
                    format!(
                        "Cannot open {} ({e}). Run make portal-access and reconnect the portal.",
                        self.path.display()
                    ),
                )
            })?;
        if file.metadata()?.ino() != self.inode || detect().as_ref() != Some(self) {
            return Err(io::Error::other(
                "Portal changed. Reconnect it and try again.",
            ));
        }
        Usb::open(file)
    }
}
