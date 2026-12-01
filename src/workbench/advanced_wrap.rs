// A single STA owns the system text layout host. Workbench input and Direct2D painting stay on the UI thread.
use super::{projection::WrapKey, *};
use crate::editor::{
    model::ContentChanged,
    piece_tree::PieceTree,
    view_lines::WrapIndex,
    wrapping::{
        advanced::{Computer, Config},
        Injection,
    },
};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    mpsc, Arc,
};
use windows_sys::Win32::{System::Threading::GetCurrentThreadId, UI::WindowsAndMessaging::*};

pub(super) struct Work {
    pub key: WrapKey,
    pub config: Config,
    pub buffer: PieceTree,
    pub injections: HashMap<usize, Vec<Injection>>,
    pub previous: Option<(Arc<WrapIndex>, Arc<ContentChanged>)>,
    pub cancel: Arc<AtomicBool>,
}
enum Message {
    Measure(Box<Work>),
    Release,
}
#[derive(Default)]
pub(super) struct Worker {
    tx: Option<mpsc::Sender<Message>>,
    thread: Option<std::thread::JoinHandle<()>>,
    active: bool,
    shutdown: Arc<AtomicBool>,
    thread_id: Arc<AtomicU32>,
    tickets: HashMap<u64, std::sync::Weak<AtomicBool>>,
}
impl Worker {
    fn wake(&self) {
        let id = self.thread_id.load(Ordering::Acquire);
        if id != 0 {
            unsafe {
                PostThreadMessageW(id, WM_NULL, 0, 0);
            }
        }
    }
    pub fn started(&self) -> bool {
        self.active
    }
    pub fn retain_jobs(&mut self, valid: impl Fn(u64, &Arc<AtomicBool>) -> bool) {
        self.tickets.retain(|&owner, t| {
            let Some(t) = t.upgrade() else {
                return false;
            };
            if valid(owner, &t) {
                true
            } else {
                t.store(true, Ordering::Release);
                false
            }
        });
    }
    pub fn stop(&mut self) {
        self.retain_jobs(|_, _| false);
        if std::mem::take(&mut self.active) {
            if let Some(tx) = &self.tx {
                let _ = tx.send(Message::Release);
            }
            self.wake();
        }
    }
    pub fn submit(
        &mut self,
        work: Work,
        profile: PathBuf,
        proxy: winit::event_loop::EventLoopProxy<Job>,
    ) -> Result<(), String> {
        if self.tx.is_none() {
            let (tx, rx) = mpsc::channel();
            let id = Arc::new(AtomicU32::new(0));
            self.thread_id = id.clone();
            let shutdown = self.shutdown.clone();
            self.thread = Some(
                std::thread::Builder::new()
                    .name("advanced word wrap".into())
                    .spawn(move || run(rx, id, profile, proxy, shutdown))
                    .map_err(|e| e.to_string())?,
            );
            self.tx = Some(tx);
        }
        self.tickets
            .insert(work.key.owner, Arc::downgrade(&work.cancel));
        self.tx
            .as_ref()
            .unwrap()
            .send(Message::Measure(Box::new(work)))
            .map_err(|_| "The advanced wrapping worker stopped".to_owned())?;
        self.active = true;
        self.wake();
        Ok(())
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        self.stop();
        drop(self.tx.take());
        self.wake();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
fn run(
    rx: mpsc::Receiver<Message>,
    id: Arc<AtomicU32>,
    profile: PathBuf,
    proxy: winit::event_loop::EventLoopProxy<Job>,
    shutdown: Arc<AtomicBool>,
) {
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        id.store(GetCurrentThreadId(), Ordering::Release);
    }
    let mut host = None;
    loop {
        let job = match rx.try_recv() {
            Ok(Message::Measure(work)) => *work,
            Ok(Message::Release) => {
                host = None;
                continue;
            }
            Err(mpsc::TryRecvError::Disconnected) => break,
            Err(mpsc::TryRecvError::Empty) => {
                unsafe {
                    if GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) <= 0 {
                        break;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                continue;
            }
        };
        let keep = || !job.cancel.load(Ordering::Acquire);
        if !keep() {
            continue;
        }
        let result = (|| {
            if host.is_none() {
                host = Some(Computer::with_shutdown(&profile, shutdown.clone())?);
            }
            let computer = host.as_ref().unwrap();
            let mut config = job.config.clone();
            let measured = computer.font_metrics(&config.font.base)?;
            config.font.space = f64::from(measured.space);
            config.widths = [
                f64::from(measured.half),
                f64::from(measured.full),
                f64::from(config.font.base.size),
            ];
            config.rules.two_cell &= measured.monospace;
            if let Some((remaining, limit, indicator)) = job.key.viewport {
                let remaining = f32::from_bits(remaining);
                let room = remaining - minimap::width(remaining, measured.half) as f32 - 16.;
                config.columns = ((room / measured.half).floor().max(1.) as usize)
                    .saturating_sub(usize::from(indicator))
                    .max(1)
                    .min(limit);
            }
            WrapIndex::measured(
                &job.buffer,
                &config,
                &job.injections,
                job.previous.as_ref().map(|(p, e)| (p.as_ref(), e.as_ref())),
                host.as_ref().unwrap(),
                keep,
            )
        })();
        if !keep() {
            continue;
        }
        if result.is_err() {
            host = None;
        }
        let event = Job::Measured(job.key, job.cancel, result.map(Arc::new));
        if proxy.send_event(event).is_err() {
            break;
        }
    }
    id.store(0, Ordering::Release);
}
