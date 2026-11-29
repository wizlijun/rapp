//! Windows process supervision: job object (`KILL_ON_JOB_CLOSE | BREAKAWAY_OK`),
//! no console window, polite stop via stdin EOF with grace timeout then job termination.

use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::process::{Child, ChildStdin, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

pub use crate::layout::service_args;

/// A Win32 Job Object configured with `KILL_ON_JOB_CLOSE | BREAKAWAY_OK`.
/// Closing the handle kills every process still in the job, while terminals and
/// launched user apps can cleanly break away (probes T5 & S4).
pub struct JobObject {
    handle: HANDLE,
}

// SAFETY: a Win32 job object handle can be used and closed from any thread.
unsafe impl Send for JobObject {}
unsafe impl Sync for JobObject {}

impl JobObject {
    pub fn new() -> io::Result<Self> {
        // SAFETY: null security attributes and null name create an anonymous job object.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
        // SAFETY: `info` is valid and sized to `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`.
        let ok = unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            let err = io::Error::last_os_error();
            // SAFETY: handle was just created and is owned exclusively here.
            unsafe {
                CloseHandle(handle);
            }
            return Err(err);
        }
        Ok(Self { handle })
    }

    pub fn assign(&self, child: &Child) -> io::Result<()> {
        let proc_handle = child.as_raw_handle() as HANDLE;
        // SAFETY: `self.handle` is a valid job handle and `proc_handle` is a live process handle.
        let ok = unsafe { AssignProcessToJobObject(self.handle, proc_handle) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn terminate(&self, exit_code: u32) -> io::Result<()> {
        // SAFETY: `self.handle` is a valid job handle.
        let ok = unsafe { TerminateJobObject(self.handle, exit_code) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for JobObject {
    fn drop(&mut self) {
        // SAFETY: `self.handle` is owned by this struct and closed once on drop.
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

/// One supervised child process placed inside its own `JobObject` with piped stdin.
pub struct SupervisedChild {
    job: JobObject,
    child: Child,
    stdin: Option<ChildStdin>,
    started: Instant,
}

impl SupervisedChild {
    pub fn spawn(exe: &Path, args: &[String], extra_env: &[(String, String)]) -> io::Result<Self> {
        let job = JobObject::new()?;
        let mut cmd = rapp_net::proc::command(exe);
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn()?;
        if let Err(e) = job.assign(&child) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        let stdin = child.stdin.take();
        Ok(Self { job, child, stdin, started: Instant::now() })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn uptime(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    /// Politely stops the child: drops stdin (EOF), waits up to `grace`, then terminates the job.
    pub fn stop(&mut self, grace: Duration) -> io::Result<ExitStatus> {
        self.stdin.take();
        let deadline = Instant::now() + grace;
        loop {
            if let Some(status) = self.child.try_wait()? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.job.terminate(1);
        self.child.wait()
    }
}
