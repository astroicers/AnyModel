//! Windows Job Object that kills its processes when the last handle closes.
//! The App keeps one for llama-server and never closes it, so the OS closes it
//! when the App exits for any reason (normal exit, crash, Task Manager), which
//! takes the engine down with it.

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    type Handle = *mut c_void;

    // Layouts and values match windows-sys 0.61 (Win32::System::JobObjects).
    #[repr(C)]
    #[derive(Default)]
    pub(super) struct BasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    pub(super) struct IoCounters([u64; 6]);

    #[repr(C)]
    #[derive(Default)]
    pub(super) struct ExtendedLimitInformation {
        basic: BasicLimitInformation,
        io: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(job: Handle, class: i32, info: *mut c_void, len: u32) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetLastError() -> u32;
    }

    /// Owns a job handle (stored as an integer so the type is Send + Sync).
    pub struct KillOnCloseJob(isize);

    impl KillOnCloseJob {
        pub fn new() -> Result<Self, String> {
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
                if handle.is_null() {
                    return Err(format!("CreateJobObjectW failed ({})", GetLastError()));
                }
                let job = KillOnCloseJob(handle as isize);
                let mut info = ExtendedLimitInformation::default();
                info.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok = SetInformationJobObject(
                    handle,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                    &mut info as *mut _ as *mut c_void,
                    std::mem::size_of::<ExtendedLimitInformation>() as u32,
                );
                if ok == 0 {
                    return Err(format!("SetInformationJobObject failed ({})", GetLastError()));
                }
                Ok(job)
            }
        }

        /// `process` must be a live process handle with PROCESS_SET_QUOTA and
        /// PROCESS_TERMINATE access (true for handles from spawning a child).
        pub fn assign(&self, process: std::os::windows::io::RawHandle) -> Result<(), String> {
            let ok = unsafe { AssignProcessToJobObject(self.0 as Handle, process as Handle) };
            if ok == 0 {
                return Err(format!("AssignProcessToJobObject failed ({})", unsafe { GetLastError() }));
            }
            Ok(())
        }
    }

    impl Drop for KillOnCloseJob {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0 as Handle) };
        }
    }

    /// Process-wide job for the engine; intentionally never dropped.
    pub fn engine_job() -> Option<&'static KillOnCloseJob> {
        static JOB: OnceLock<Option<KillOnCloseJob>> = OnceLock::new();
        JOB.get_or_init(|| match KillOnCloseJob::new() {
            Ok(job) => Some(job),
            Err(e) => {
                eprintln!("engine job object unavailable: {e}");
                None
            }
        })
        .as_ref()
    }
}

#[cfg(target_os = "windows")]
pub use imp::engine_job;

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::imp::*;
    use std::os::windows::io::AsRawHandle;
    use std::time::{Duration, Instant};

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn struct_layout_matches_windows_sdk() {
        assert_eq!(std::mem::size_of::<BasicLimitInformation>(), 64);
        assert_eq!(std::mem::size_of::<ExtendedLimitInformation>(), 144);
    }

    fn sleeper() -> std::process::Child {
        let python = [
            std::env::var("ANYMODEL_TEST_PYTHON").unwrap_or_default(),
            r"D:\anymodel-data\python\python.exe".into(),
        ]
        .into_iter()
        .map(std::path::PathBuf::from)
        .find(|p| p.is_file())
        .expect("no python for test; set ANYMODEL_TEST_PYTHON");
        std::process::Command::new(python)
            .args(["-I", "-c", "import time; time.sleep(60)"])
            .spawn()
            .unwrap()
    }

    fn exits_within(child: &mut std::process::Child, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            if child.try_wait().unwrap().is_some() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }

    #[test]
    fn closing_the_job_kills_assigned_process() {
        let mut child = sleeper();
        let job = KillOnCloseJob::new().unwrap();
        job.assign(child.as_raw_handle()).unwrap();
        assert!(!exits_within(&mut child, Duration::from_millis(500)), "exited before the job closed");
        drop(job);
        let died = exits_within(&mut child, Duration::from_secs(3));
        if !died {
            let _ = child.kill();
        }
        assert!(died, "process survived its job being closed");
    }

    #[test]
    fn unassigned_process_is_not_affected() {
        let mut child = sleeper();
        drop(KillOnCloseJob::new().unwrap());
        let survived = !exits_within(&mut child, Duration::from_millis(800));
        let _ = child.kill();
        assert!(survived);
    }
}
