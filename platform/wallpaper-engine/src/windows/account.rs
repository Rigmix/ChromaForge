//! Same-account check limited to the exact selected process and this process.
//! No token privileges, groups, account names, or process lists are collected.

use std::{
    mem::size_of,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use windows_sys::Win32::{
    Foundation::HANDLE,
    Security::{
        GetTokenInformation, IsValidSid, SECURITY_MAX_SID_SIZE, TOKEN_ELEVATION, TOKEN_QUERY,
        TOKEN_USER, TokenElevation, TokenUser,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

const SID_HEADER_BYTES: usize = 8;
const SID_SUBAUTHORITY_BYTES: usize = 4;
const TOKEN_BUFFER_WORDS: usize = 64;
const MAX_SID_BYTES: usize = SECURITY_MAX_SID_SIZE as usize;

#[derive(Eq, PartialEq)]
struct AccountSid {
    bytes: [u8; MAX_SID_BYTES],
    length: usize,
}

fn token_for(process: HANDLE) -> Option<OwnedHandle> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: process is an exact valid process handle (or the current process
    // pseudohandle); token has valid writable storage. Request TOKEN_QUERY only.
    let ok = unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) };
    if ok == 0 || token.is_null() {
        return None;
    }
    // SAFETY: on success OpenProcessToken returns a real owned HANDLE.
    Some(unsafe { OwnedHandle::from_raw_handle(token) })
}

fn sid_size(count: u8, remaining: usize) -> Option<usize> {
    let length =
        SID_HEADER_BYTES.checked_add(usize::from(count).checked_mul(SID_SUBAUTHORITY_BYTES)?)?;
    (length <= MAX_SID_BYTES && length <= remaining).then_some(length)
}

fn non_elevated(token: &OwnedHandle) -> bool {
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 1 };
    let expected = size_of::<TOKEN_ELEVATION>() as u32;
    let mut returned = 0;
    // SAFETY: token is owned and both output pointers have the declared storage.
    let ok = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            expected,
            &mut returned,
        )
    };
    ok != 0 && returned == expected && elevation.TokenIsElevated == 0
}

fn account_sid(process: HANDLE) -> Option<AccountSid> {
    let token = token_for(process)?;
    if !non_elevated(&token) {
        return None;
    }
    // A word-aligned, bounded buffer accommodates TOKEN_USER and the maximum
    // documented SID. A larger requirement fails closed, without another allocation.
    let mut buffer = [0usize; TOKEN_BUFFER_WORDS];
    let capacity = size_of::<[usize; TOKEN_BUFFER_WORDS]>();
    let mut returned = 0u32;
    // SAFETY: token is owned, buffer has the indicated writable capacity and
    // returned is a valid out-pointer. Read the buffer only on nonzero success.
    let ok = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            capacity as u32,
            &mut returned,
        )
    };
    let length = returned as usize;
    if ok == 0 || length < size_of::<TOKEN_USER>() || length > capacity {
        return None;
    }
    let base = buffer.as_ptr().addr();
    // SAFETY: the successful call supplied a TOKEN_USER structure at the
    // word-aligned buffer start, checked to fit the returned length.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let offset = sid.addr().checked_sub(base)?;
    if offset < size_of::<TOKEN_USER>() || offset.checked_add(SID_HEADER_BYTES)? > length {
        return None;
    }
    // SAFETY: this reads the initialized returned prefix of the original
    // stack buffer; offset and header size were checked above. A SID is a
    // binary format: revision, count, 6-byte authority, 4-byte subauthorities.
    let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), length) };
    let size = sid_size(bytes[offset + 1], length - offset)?;
    // SAFETY: the candidate pointer and complete count-derived SID extent are
    // inside the buffer. IsValidSid validates its revision and count.
    if unsafe { IsValidSid(sid) } == 0 {
        return None;
    }
    let mut result = AccountSid {
        bytes: [0; MAX_SID_BYTES],
        length: size,
    };
    result.bytes[..size].copy_from_slice(&bytes[offset..offset + size]);
    Some(result)
}

pub(super) fn same_non_elevated_account(selected: &OwnedHandle) -> bool {
    // SAFETY: GetCurrentProcess returns a valid non-owned current-process
    // pseudohandle. Never close it; only its separately opened token is owned.
    let current = unsafe { GetCurrentProcess() };
    // Two well-formed SID binary representations match only if the authorities,
    // revision, counts and subauthorities match. Both local copies are dropped.
    account_sid(current)
        .zip(account_sid(selected.as_raw_handle()))
        .is_some_and(|(own, target)| own == target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sid_size_checks_actual_buffer_and_official_maximum() {
        assert_eq!(sid_size(0, 8), Some(8));
        assert_eq!(sid_size(1, 11), None);
        assert_eq!(sid_size(15, 68), Some(68));
        assert_eq!(sid_size(16, 1000), None);
        assert_eq!(sid_size(255, usize::MAX), None);
    }
}
