// The plugin atomically replaces a marker in the private agent directory. Never
// reuse the configured fallback port when Desktop exits or the marker is stale.
use std::{io::Read, path::Path};

#[derive(PartialEq, Eq, Clone, Debug)]
pub(super) struct Endpoint {
    pub port: u16,
    pid: u32,
    instance: String,
}

fn parse(text: &str) -> Option<Endpoint> {
    let mut parts = text.split_whitespace();
    let port = parts.next()?.parse().ok()?;
    let pid = parts.next()?.parse().ok()?;
    let instance = parts.next()?;
    if port == 0
        || pid == 0
        || parts.next().is_some()
        || instance.len() != 36
        || !instance.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
    {
        return None;
    }
    Some(Endpoint {
        port,
        pid,
        instance: instance.to_owned(),
    })
}

pub(super) fn current(path: &Path) -> Option<Endpoint> {
    let file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > 80 {
        return None;
    }
    let mut text = String::new();
    file.take(81).read_to_string(&mut text).ok()?;
    let endpoint = parse(&text)?;
    running(endpoint.pid, &meta).then_some(endpoint)
}

fn running(pid: u32, marker: &std::fs::Metadata) -> bool {
    use std::os::windows::{
        fs::MetadataExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use windows_sys::Win32::{
        Foundation::{FILETIME, WAIT_TIMEOUT},
        System::Threading::{
            GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        },
    };
    // SAFETY: OpenProcess returns a new handle or null. OwnedHandle closes it
    // once; all output pointers are live with the indicated buffer lengths.
    unsafe {
        let raw = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        );
        if raw.is_null() {
            return false;
        }
        let handle = OwnedHandle::from_raw_handle(raw);
        let raw = handle.as_raw_handle();
        let mut path = [0_u16; 1024];
        let mut size = path.len() as u32;
        let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
        if WaitForSingleObject(raw, 0) != WAIT_TIMEOUT
            || QueryFullProcessImageNameW(raw, 0, path.as_mut_ptr(), &mut size) == 0
            || GetProcessTimes(raw, &mut created, &mut exited, &mut kernel, &mut user) == 0
        {
            return false;
        }
        let start = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
        start <= marker.last_write_time()
            && String::from_utf16_lossy(&path[..size as usize]).ends_with("\\DeepSeek Harness.exe")
    }
}

#[test]
fn marker_format() {
    let uuid = "10000000-1111-4000-8000-000000000000";
    assert_eq!(parse(&format!("52893 12 {uuid}\n")).unwrap().port, 52893);
    for prefix in ["0 12", "1234 0", "65536 12", "remote:8888 12", "42 12 x"] {
        assert!(parse(&format!("{prefix} {uuid}")).is_none());
    }
    assert!(parse("52893 12 malformed").is_none());
}
