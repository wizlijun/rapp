//! Windows process supervision: job object (`KILL_ON_JOB_CLOSE | BREAKAWAY_OK`),
//! no console window, polite stop via stdin EOF with grace timeout then job termination.

use std::io;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::path::Path;
use std::process::{Child, ChildStdin, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};

use crate::elevate::Started;
pub use crate::layout::service_args;

/// Strategy for launching the supervised `rapp-service` process:
/// user mode uses a plain child; system mode uses `elevate::start_as_user` / `start_as_system`.
pub trait Launcher: Send + Sync {
    fn launch(&self) -> io::Result<Started>;
}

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
        self.assign_handle(child.as_raw_handle() as HANDLE)
    }

    pub(crate) fn assign_handle(&self, proc_handle: HANDLE) -> io::Result<()> {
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

/// One supervised process backed by `elevate::Started` and a kill-on-close `JobObject`.
pub struct SupervisedProcess {
    job: JobObject,
    pid: u32,
    process: OwnedHandle,
    stdin: Option<OwnedHandle>,
    started: Instant,
}

impl SupervisedProcess {
    pub fn from_started(job: JobObject, started: Started) -> Self {
        Self {
            job,
            pid: started.pid,
            process: started.process,
            stdin: started.stdin,
            started: Instant::now(),
        }
    }

    pub fn launch_with(launcher: &dyn Launcher) -> io::Result<Self> {
        let job = JobObject::new()?;
        let started = launcher.launch()?;
        if let Err(e) = job.assign_handle(started.process.as_raw_handle() as HANDLE) {
            let _ = job.terminate(1);
            return Err(e);
        }
        Ok(Self::from_started(job, started))
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn uptime(&self) -> Duration {
        self.started.elapsed()
    }

    /// Non-blocking exit check; returns `Ok(Some(exit_code))` once the process has exited.
    pub fn try_wait(&self) -> io::Result<Option<u32>> {
        let h = self.process.as_raw_handle() as HANDLE;
        // SAFETY: `h` is a valid process handle owned by `self.process`.
        let wait = unsafe { WaitForSingleObject(h, 0) };
        if wait == WAIT_OBJECT_0 {
            let mut code = 0u32;
            if unsafe { GetExitCodeProcess(h, &mut code) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Some(code))
        } else {
            Ok(None)
        }
    }

    /// Politely stops the process: closes stdin (EOF), polls up to `grace`, then terminates the job.
    pub fn stop(&mut self, grace: Duration) -> io::Result<u32> {
        self.stdin.take();
        let deadline = Instant::now() + grace;
        loop {
            if let Some(code) = self.try_wait()? {
                return Ok(code);
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let _ = self.job.terminate(1);
        let h = self.process.as_raw_handle() as HANDLE;
        // SAFETY: wait briefly for terminated process handle to signal.
        unsafe {
            WaitForSingleObject(h, 5_000);
        }
        let mut code = 1u32;
        unsafe {
            let _ = GetExitCodeProcess(h, &mut code);
        }
        Ok(code)
    }
}
