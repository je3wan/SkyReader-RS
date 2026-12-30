//! SkyEditGUI dump interoperability. Delegate both legacy primitives to OpenSSL.
use std::ffi::{c_int, c_uint, c_void};
use std::ptr;

use crate::figure::{Dump, Encoding, Error};

type Handle = *mut c_void;
#[link(name = "crypto")]
unsafe extern "C" {
    fn RAND_bytes(buf: *mut u8, len: c_int) -> c_int;
    fn EVP_CIPHER_CTX_new() -> Handle;
    fn EVP_CIPHER_CTX_free(ctx: Handle);
    fn EVP_aes_128_ecb() -> Handle;
    fn EVP_md5() -> Handle;
    fn EVP_Digest(
        data: *const u8,
        len: usize,
        out: *mut u8,
        size: *mut c_uint,
        md: Handle,
        engine: Handle,
    ) -> c_int;
    fn EVP_CipherInit_ex(
        ctx: Handle,
        cipher: Handle,
        engine: Handle,
        key: *const u8,
        iv: *const u8,
        enc: c_int,
    ) -> c_int;
    fn EVP_CIPHER_CTX_set_padding(ctx: Handle, pad: c_int) -> c_int;
    fn EVP_CipherUpdate(
        ctx: Handle,
        out: *mut u8,
        len: *mut c_int,
        input: *const u8,
        n: c_int,
    ) -> c_int;
    fn EVP_CipherFinal_ex(ctx: Handle, out: *mut u8, len: *mut c_int) -> c_int;
}

struct Context(Handle);
impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: this wrapper uniquely owns the context allocated below.
        unsafe { EVP_CIPHER_CTX_free(self.0) }
    }
}

pub(crate) fn convert(mut bytes: Dump, target: Encoding) -> Result<Dump, Error> {
    // SAFETY: no parameters. A null result is handled before use.
    let ctx = Context(unsafe { EVP_CIPHER_CTX_new() });
    if ctx.0.is_null() {
        return Err(Error::Codec);
    }
    let mut input = [0; 86];
    input[..32].copy_from_slice(&bytes[..32]);
    input[33..].copy_from_slice(b" Copyright (C) 2010 Activision. All Rights Reserved. ");
    for (i, block) in bytes.chunks_exact_mut(16).enumerate().skip(8) {
        if i % 4 == 3 {
            continue;
        }
        input[32] = i as u8;
        let mut digest = [0; 64];
        let mut size = 0;
        let mut output = [0; 48];
        let mut n = 0;
        let mut tail = 0;
        // SAFETY: the digest buffer holds EVP_MAX_MD_SIZE. AES reads a 16-byte
        // key and a full block. Update has room for two blocks and final one
        // more. No data pointers survive this call sequence.
        let ok = unsafe {
            EVP_Digest(
                input.as_ptr(),
                input.len(),
                digest.as_mut_ptr(),
                &mut size,
                EVP_md5(),
                ptr::null_mut(),
            ) == 1
                && size == 16
                && EVP_CipherInit_ex(
                    ctx.0,
                    EVP_aes_128_ecb(),
                    ptr::null_mut(),
                    digest.as_ptr(),
                    ptr::null(),
                    i32::from(target == Encoding::Encrypted),
                ) == 1
                && EVP_CIPHER_CTX_set_padding(ctx.0, 0) == 1
                && EVP_CipherUpdate(ctx.0, output.as_mut_ptr(), &mut n, block.as_ptr(), 16) == 1
                && n == 16
                && EVP_CipherFinal_ex(ctx.0, output[16..].as_mut_ptr(), &mut tail) == 1
                && tail == 0
        };
        if !ok {
            return Err(Error::Codec);
        }
        block.copy_from_slice(&output[..16]);
    }
    Ok(bytes)
}

pub(crate) fn random_serial() -> Result<[u8; 4], Error> {
    let mut serial = [0; 4];
    // SAFETY: RAND_bytes fills exactly the length of the live array.
    if unsafe { RAND_bytes(serial.as_mut_ptr(), 4) } != 1 {
        return Err(Error::Invalid("Cannot generate a new serial number."));
    }
    Ok(serial)
}
