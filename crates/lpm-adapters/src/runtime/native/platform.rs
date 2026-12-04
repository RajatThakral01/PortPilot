//! OS-specific process-tree control.
//!
//! * Unix: each service runs in its own process group (`setpgid(0,0)`);
//!   graceful = `SIGTERM` to the group, force = `SIGKILL` to the group.
//! * Windows: `CREATE_NEW_PROCESS_GROUP` + a Job Object with
//!   `KILL_ON_JOB_CLOSE`; graceful = `CTRL_BREAK_EVENT`, force =
//!   `TerminateJobObject`.

#[cfg(unix)]
pub(crate) use unix_impl::*;
#[cfg(windows)]
pub(crate) use windows_impl::*;

#[cfg(unix)]
mod unix_impl {
    use tokio::process::{Child, Command};

    /// A process group.
    pub(crate) struct Group {
        pgid: i32,
    }

    pub(crate) fn prepare(cmd: &mut Command) {
        cmd.process_group(0);
    }

    pub(crate) fn attach(_child: &Child, pid: u32) -> std::io::Result<Group> {
        Ok(Group { pgid: pid as i32 })
    }

    pub(crate) fn group_for_pid(pid: u32) -> Group {
        Group { pgid: pid as i32 }
    }

    pub(crate) fn graceful(g: &Group) {
        if g.pgid > 1 {
            // SAFETY: plain syscall on a positive process-group id.
            unsafe {
                libc::killpg(g.pgid, libc::SIGTERM);
            }
        }
    }

    pub(crate) fn force_kill(g: &Group) {
        if g.pgid > 1 {
            // SAFETY: plain syscall on a positive process-group id.
            unsafe {
                libc::killpg(g.pgid, libc::SIGKILL);
            }
        }
    }
}

#[cfg(windows)]
mod windows_impl {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};

    use tokio::process::{Child, Command};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Console::{
        AttachConsole, FreeConsole, GenerateConsoleCtrlEvent, CTRL_BREAK_EVENT,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;

    /// A job object containing the service's process tree.
    pub(crate) struct Group {
        job: usize,
        pid: u32,
    }

    impl Drop for Group {
        fn drop(&mut self) {
            if self.job != 0 {
                // SAFETY: `job` is a handle we created and own exclusively.
                unsafe {
                    CloseHandle(self.job as HANDLE);
                }
            }
        }
    }

    pub(crate) fn prepare(cmd: &mut Command) {
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }

    pub(crate) fn attach(child: &Child, pid: u32) -> std::io::Result<Group> {
        // SAFETY: Win32 calls with valid arguments; handles are checked.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let group = Group {
                job: job as usize,
                pid,
            };
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const c_void,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
            {
                return Err(std::io::Error::last_os_error());
            }
            let Some(handle) = child.raw_handle() else {
                return Err(std::io::Error::other("child has no handle"));
            };
            if AssignProcessToJobObject(job, handle as HANDLE) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(group)
        }
    }

    /// Group for an adopted pid (no job object available).
    pub(crate) fn group_for_pid(pid: u32) -> Group {
        Group { job: 0, pid }
    }

    /// Serializes console attach/detach (a process has at most one console).
    static CONSOLE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    pub(crate) fn graceful(g: &Group) {
        if g.pid == 0 {
            return;
        }
        // SAFETY: targets only the child's own process group (pid != 0).
        if unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, g.pid) } != 0 {
            return;
        }
        // No shared console: PortPilot runs without one (the desktop app's
        // service is a GUI process), so each service got its own hidden
        // console. Attach to it just long enough to send the event; otherwise
        // every stop would wait out the whole grace period.
        let _guard = CONSOLE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: plain Win32 calls; the event only reaches the service's own
        // process group (PortPilot is not in it), and the console is freed again.
        unsafe {
            if AttachConsole(g.pid) != 0 {
                GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, g.pid);
                FreeConsole();
            }
        }
    }

    pub(crate) fn force_kill(g: &Group) {
        if g.job != 0 {
            // SAFETY: valid job handle owned by `g`.
            unsafe {
                TerminateJobObject(g.job as HANDLE, 1);
            }
        } else if g.pid != 0 {
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &g.pid.to_string(), "/T", "/F"])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
}
