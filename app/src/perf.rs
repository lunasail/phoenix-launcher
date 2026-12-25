//! How a game ran: frames from Windows' own event log and the graphics card's temperature.
//! Nothing is put into the game. Windows only lets some accounts listen to frames, so that part needs one yes first.
use std::sync::Mutex;
use windows_sys::core::GUID;
use windows_sys::Wdk::Graphics::Direct3D::*;
use windows_sys::Win32::System::Diagnostics::Etw::*;

/// Frame times in steps of a quarter millisecond, the last one holds everything slower.
const STEPS: usize = 800;

#[derive(Clone)]
struct Seen {
    pid: u32,
    last: i64,
    n: u64,
    slow: Vec<u32>,
}
static SEEN: Mutex<Vec<Seen>> = Mutex::new(vec![]);

/// What a whole session adds up to.
#[derive(Clone, Debug)]
pub struct Tally {
    pub secs: f64,
    frames: u64,
    slow: Vec<u32>,
    heat: u64,
    heats: u64,
    hot: u32,
}
impl Default for Tally {
    fn default() -> Self {
        Tally { secs: 0.0, frames: 0, slow: vec![0; STEPS], heat: 0, heats: 0, hot: 0 }
    }
}
impl Tally {
    pub fn warm(&mut self, t: u32) {
        self.heat += t as u64;
        self.heats += 1;
        self.hot = self.hot.max(t);
    }
    /// Average frames a second, the slowest hundredth, average temperature and the highest one. 0 when unknown.
    pub fn sum(&self) -> (f32, f32, u32, u32) {
        let temp = self.heat.checked_div(self.heats).unwrap_or(0) as u32;
        // a few seconds or a handful of frames say nothing about how a game runs
        if self.secs < 20.0 || (self.frames as f64) < self.secs * 5.0 {
            return (0.0, 0.0, temp, self.hot);
        }
        let mut left = (self.slow.iter().map(|n| *n as u64).sum::<u64>() / 100).max(1);
        let mut at = 0;
        for (i, n) in self.slow.iter().enumerate().rev() {
            if left <= *n as u64 {
                at = i;
                break;
            }
            left -= *n as u64;
        }
        let one = |v: f64| (v * 10.0).round() as f32 / 10.0;
        (one(self.frames as f64 / self.secs), one(1000.0 / ((at as f64 + 0.5) * 0.25)), temp, self.hot)
    }
}

/// Adds up one more frame at `t`, in tenths of a microsecond.
fn frame(s: &mut Seen, t: i64) {
    let d = t - s.last;
    if s.last > 0 && d > 0 {
        s.slow[((d / 2500) as usize).min(STEPS - 1)] += 1;
    }
    s.last = t;
    s.n += 1;
}

const DXGI: GUID = GUID::from_u128(0xCA11C036_0102_4A2D_A6AD_F03CFED5D3C9);
const D3D9: GUID = GUID::from_u128(0x783ACA0A_790E_4D7F_8451_AA850511C6B9);

unsafe extern "system" fn hear(r: *mut EVENT_RECORD) {
    let r = &*r;
    let (id, by) = (r.EventHeader.EventDescriptor.Id, r.EventHeader.ProviderId.data1);
    if !(by == DXGI.data1 && matches!(id, 42 | 55) || by == D3D9.data1 && id == 1) {
        return;
    }
    // a trial that shows nothing isn't a frame
    let at = if r.EventHeader.Flags as u32 & EVENT_HEADER_FLAG_32_BIT_HEADER != 0 { 4 } else { 8 };
    if r.UserDataLength as usize >= at + 4 && !r.UserData.is_null() && (r.UserData as *const u8).add(at).cast::<u32>().read_unaligned() & 1 != 0 {
        return;
    }
    if let Ok(mut l) = SEEN.lock() {
        if let Some(s) = l.iter_mut().find(|s| s.pid == r.EventHeader.ProcessId) {
            frame(s, r.EventHeader.TimeStamp);
        }
    }
}

/// Listening to frames. It ends when this is dropped.
pub struct Ear {
    h: CONTROLTRACE_HANDLE,
    name: Vec<u16>,
}
struct Props(Vec<u64>);
impl Props {
    fn new() -> Self {
        let size = size_of::<EVENT_TRACE_PROPERTIES>() + 1024;
        let mut b = vec![0u64; size.div_ceil(8)];
        let p = b.as_mut_ptr().cast::<EVENT_TRACE_PROPERTIES>();
        unsafe {
            (*p).Wnode.BufferSize = size as u32;
            (*p).Wnode.ClientContext = 1;
            (*p).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
            (*p).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
            (*p).BufferSize = 64;
            (*p).FlushTimer = 1;
            (*p).LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
        }
        Props(b)
    }
    fn at(&mut self) -> *mut EVENT_TRACE_PROPERTIES {
        self.0.as_mut_ptr().cast()
    }
}
impl Ear {
    /// Nothing when Windows doesn't allow it.
    pub fn open(name: &str) -> Option<Self> {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        unsafe {
            let mut h: CONTROLTRACE_HANDLE = std::mem::zeroed();
            let mut go = || StartTraceW(&mut h, name.as_ptr(), Props::new().at());
            let mut r = go();
            // left over from a Phoenix that was ended
            if r == 183 {
                ControlTraceW(std::mem::zeroed(), name.as_ptr(), Props::new().at(), EVENT_TRACE_CONTROL_STOP);
                r = go();
            }
            if r != 0 {
                return None;
            }
            let ear = Ear { h, name };
            for (by, ids) in [(&DXGI, vec![42u16, 55]), (&D3D9, vec![1u16])] {
                // only the frames themselves are sent, so listening costs next to nothing
                let mut want = vec![0u8; 4 + ids.len() * 2];
                want[0] = 1;
                want[2] = ids.len() as u8;
                for (i, id) in ids.iter().enumerate() {
                    want[4 + i * 2..6 + i * 2].copy_from_slice(&id.to_le_bytes());
                }
                let mut f: EVENT_FILTER_DESCRIPTOR = std::mem::zeroed();
                f.Ptr = want.as_ptr() as u64;
                f.Size = want.len() as u32;
                f.Type = EVENT_FILTER_TYPE_EVENT_ID;
                let mut p: ENABLE_TRACE_PARAMETERS = std::mem::zeroed();
                p.Version = 2;
                p.EnableFilterDesc = &mut f;
                p.FilterDescCount = 1;
                EnableTraceEx2(ear.h, by, EVENT_CONTROL_CODE_ENABLE_PROVIDER, 4, 0, 0, 0, &p);
            }
            Some(ear)
        }
    }
    /// Starts reading what comes in.
    pub fn listen(&self) {
        let mut name = self.name.clone();
        std::thread::spawn(move || unsafe {
            let mut l: EVENT_TRACE_LOGFILEW = std::mem::zeroed();
            l.LoggerName = name.as_mut_ptr();
            l.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            l.Anonymous2.EventRecordCallback = Some(hear);
            let h = OpenTraceW(&mut l);
            // an unusable handle has every bit set
            if h.Value != u64::MAX && h.Value != 0xffff_ffff {
                ProcessTrace(&h, 1, std::ptr::null(), std::ptr::null());
                CloseTrace(h);
            }
        });
    }
}
impl Drop for Ear {
    fn drop(&mut self) {
        unsafe { ControlTraceW(self.h, std::ptr::null(), Props::new().at(), EVENT_TRACE_CONTROL_STOP) };
    }
}
/// Whether Windows lets this account listen.
pub fn allowed() -> bool {
    Ear::open(&format!("PhoenixCheck{}", std::process::id())).is_some()
}

/// Which programs count from now on.
pub fn watch(pids: &[u32]) {
    let mut l = SEEN.lock().unwrap();
    l.retain(|s| pids.contains(&s.pid));
    for p in pids {
        if !l.iter().any(|s| s.pid == *p) {
            l.push(Seen { pid: *p, last: 0, n: 0, slow: vec![0; STEPS] });
        }
    }
}
/// Moves what was seen since the last call into a session's tally. A second that doesn't count is thrown away.
pub fn take(pids: &[u32], to: &mut Tally, secs: f64, counts: bool) {
    let mut l = SEEN.lock().unwrap();
    for s in l.iter_mut().filter(|s| pids.contains(&s.pid)) {
        if counts {
            to.frames += s.n;
            to.slow.iter_mut().zip(&s.slow).for_each(|(a, b)| *a += b);
        } else {
            s.last = 0;
        }
        s.n = 0;
        s.slow.fill(0);
    }
    if counts {
        to.secs += secs;
    }
}

/// How warm the busiest graphics card is, the same number Task Manager shows. No admin rights and no maker's tools needed.
pub fn gpu() -> Option<u32> {
    unsafe {
        let mut list: [D3DKMT_ADAPTERINFO; 16] = std::mem::zeroed();
        let mut e: D3DKMT_ENUMADAPTERS2 = std::mem::zeroed();
        e.NumAdapters = 16;
        e.pAdapters = list.as_mut_ptr();
        if D3DKMTEnumAdapters2(&mut e) != 0 {
            return None;
        }
        let mut best = 0;
        for a in &list[..(e.NumAdapters as usize).min(16)] {
            let mut d: D3DKMT_ADAPTER_PERFDATA = std::mem::zeroed();
            let mut q: D3DKMT_QUERYADAPTERINFO = std::mem::zeroed();
            q.hAdapter = a.hAdapter;
            q.Type = KMTQAITYPE_ADAPTERPERFDATA;
            q.pPrivateDriverData = (&raw mut d).cast();
            q.PrivateDriverDataSize = size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32;
            // tenths of a degree
            if D3DKMTQueryAdapterInfo(&mut q) == 0 && (100..1300).contains(&d.Temperature) {
                best = best.max((d.Temperature + 5) / 10);
            }
            D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: a.hAdapter });
        }
        (best > 0).then_some(best)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_become_an_average_and_a_low() {
        let mut s = Seen { pid: 1, last: 0, n: 0, slow: vec![0; STEPS] };
        // 100 a second, and every 50th frame takes 40 ms
        let mut t = 1;
        for i in 0..3000 {
            frame(&mut s, t);
            t += if i % 50 == 49 { 400_000 } else { 100_000 };
        }
        SEEN.lock().unwrap().push(Seen { pid: 77, ..s });
        let mut a = Tally::default();
        take(&[77], &mut a, 31.8, true);
        a.warm(60);
        a.warm(71);
        let (fps, low, temp, hot) = a.sum();
        assert!((fps - 94.3).abs() < 0.2, "{fps}");
        assert!((low - 25.0).abs() < 1.0, "{low}");
        assert_eq!((temp, hot), (65, 71));
        take(&[77], &mut a, 1.0, true);
        assert_eq!(a.frames, 3000, "nothing counts twice");
    }

    #[test]
    fn too_little_says_nothing() {
        let a = Tally { secs: 5.0, frames: 300, ..Default::default() };
        assert_eq!(a.sum().0, 0.0);
        assert_eq!(Tally { secs: 600.0, frames: 40, ..Default::default() }.sum().0, 0.0);
    }

    #[test]
    fn the_card_has_a_sane_temperature() {
        if let Some(t) = gpu() {
            assert!((10..130).contains(&t), "{t}");
            println!("graphics card at {t}, frames allowed: {}", allowed());
        }
    }
}
