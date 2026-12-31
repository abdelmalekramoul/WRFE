//! A private helper (rclone) must not keep listening after the file manager exits.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::Child;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::*;

/// Keep the returned handle for the child's lifetime. Windows closes it even on a crash.
pub fn private_job(child: &Child) -> windows::core::Result<OwnedHandle> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    // A browser opened for sign-in must be free to outlive the helper.
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
    // SAFETY: the new handle has one owner, the process handle is borrowed, and the
    // information class and byte count describe the live structure passed here.
    unsafe {
        let job = CreateJobObjectW(None, None)?;
        let owner = OwnedHandle::from_raw_handle(job.0);
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, std::ptr::from_ref(&limits).cast(), std::mem::size_of_val(&limits) as u32)?;
        AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()))?;
        Ok(owner)
    }
}


