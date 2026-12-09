//! Library jobs: downloads and indexing run one at a time, in order, on a
//! worker thread that exists while there is work.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use idraft_core::error::{CoreError, ErrorCode};
use idraft_core::library::{JobId, JobKind, JobState, JobStatus, SkippedFile, SourceId};

use crate::Library;

/// Finished jobs kept for `library_job` and the job list.
const KEEP_FINISHED: usize = 20;
/// An idle worker thread exits after this long; the next job starts a new one.
const IDLE: Duration = Duration::from_secs(2);

pub(crate) enum Task {
    InstallOfficial { version: String },
    AddFolder { source: SourceId },
    Refresh { sources: Vec<SourceId> },
    FetchModel { url: String, dest: PathBuf },
}

struct Queued {
    id: JobId,
    task: Task,
    source: Option<SourceId>,
}

#[derive(Default)]
struct State {
    next_id: JobId,
    statuses: Vec<JobStatus>,
    queue: VecDeque<Queued>,
    worker: bool,
    running_source: Option<SourceId>,
}

#[derive(Default)]
pub(crate) struct Jobs {
    state: Mutex<State>,
    changed: Condvar,
}

impl Jobs {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn status(&self, id: JobId) -> Option<JobStatus> {
        self.lock().statuses.iter().find(|s| s.id == id).cloned()
    }

    pub(crate) fn snapshot(&self) -> Vec<JobStatus> {
        self.lock().statuses.clone()
    }

    /// The source a running job is indexing, if any.
    pub(crate) fn running_source(&self) -> Option<SourceId> {
        self.lock().running_source
    }

    fn update(&self, id: JobId, f: impl FnOnce(&mut JobStatus)) {
        let mut st = self.lock();
        if let Some(s) = st.statuses.iter_mut().find(|s| s.id == id) {
            f(s);
        }
        drop(st);
        self.changed.notify_all();
    }
}

fn new_status(id: JobId, kind: JobKind) -> JobStatus {
    JobStatus {
        id,
        kind,
        state: JobState::Queued,
        progress: 0.0,
        message: None,
        symbols: 0,
        footprints: 0,
        skipped: Vec::new(),
        error: None,
    }
}

impl Library {
    /// Queues a job; it runs after the jobs queued before it.
    pub(crate) fn enqueue(&self, kind: JobKind, task: Task, source: Option<SourceId>) -> JobId {
        let jobs = self.jobs();
        let mut st = jobs.lock();
        st.next_id += 1;
        let id = st.next_id;
        st.statuses.push(new_status(id, kind));
        st.queue.push_back(Queued { id, task, source });
        if !st.worker {
            st.worker = true;
            let lib = self.clone();
            std::thread::Builder::new()
                .name("idraft-library-jobs".into())
                .spawn(move || lib.work())
                .expect("start the library job thread");
        }
        drop(st);
        jobs.changed.notify_all();
        id
    }

    fn work(&self) {
        let jobs = self.jobs();
        loop {
            let next = {
                let mut st = jobs.lock();
                let deadline = Instant::now() + IDLE;
                while st.queue.is_empty() {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        st.worker = false;
                        return;
                    }
                    st = jobs
                        .changed
                        .wait_timeout(st, left)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
                let next = st.queue.pop_front().expect("queue is not empty");
                st.running_source = next.source;
                next
            };
            let id = next.id;
            jobs.update(id, |s| s.state = JobState::Running);
            let progress = |p: f32| jobs.update(id, |s| s.progress = p.clamp(0.0, 1.0));
            let result = catch_unwind(AssertUnwindSafe(|| self.run(next.task, &progress)))
                .unwrap_or_else(|_| {
                    Err(CoreError::new(
                        ErrorCode::Io,
                        "the library job stopped unexpectedly",
                    ))
                });
            {
                let mut st = jobs.lock();
                st.running_source = None;
                if let Some(s) = st.statuses.iter_mut().find(|s| s.id == id) {
                    match result {
                        Ok(done) => {
                            s.state = JobState::Done;
                            s.progress = 1.0;
                            s.message = done.message;
                            s.symbols = done.symbols;
                            s.footprints = done.footprints;
                            s.skipped = done.skipped;
                        }
                        Err(e) => {
                            s.state = JobState::Failed;
                            s.error = Some(e.message);
                        }
                    }
                }
                let finished = st
                    .statuses
                    .iter()
                    .filter(|s| matches!(s.state, JobState::Done | JobState::Failed))
                    .count();
                if finished > KEEP_FINISHED {
                    let mut extra = finished - KEEP_FINISHED;
                    st.statuses.retain(|s| {
                        let old = extra > 0 && matches!(s.state, JobState::Done | JobState::Failed);
                        if old {
                            extra -= 1;
                        }
                        !old
                    });
                }
            }
            jobs.changed.notify_all();
        }
    }

    fn run(&self, task: Task, progress: &dyn Fn(f32)) -> Result<JobStatus, CoreError> {
        match task {
            Task::InstallOfficial { version } => self.install_official_now(&version, progress),
            Task::AddFolder { source } => self.ingest_folder(source, progress),
            Task::Refresh { sources } => self.refresh_all(&sources, progress),
            Task::FetchModel { url, dest } => {
                crate::official::download(&url, &dest, progress)?;
                let mut st = new_status(0, JobKind::FetchModel);
                st.message = Some(dest.to_string_lossy().into_owned());
                Ok(st)
            }
        }
    }

    /// Refreshes several sources; one that fails is reported in `skipped`
    /// and the others still refresh.
    fn refresh_all(
        &self,
        sources: &[SourceId],
        progress: &dyn Fn(f32),
    ) -> Result<JobStatus, CoreError> {
        let mut out = new_status(0, JobKind::Refresh);
        let n = sources.len().max(1) as f32;
        for (i, id) in sources.iter().enumerate() {
            let part = |p: f32| progress((i as f32 + p) / n);
            match self.refresh_source(*id, &part) {
                Ok(st) => {
                    out.symbols += st.symbols;
                    out.footprints += st.footprints;
                    out.skipped.extend(st.skipped);
                    if sources.len() == 1 {
                        out.message = st.message;
                    }
                }
                Err(e) => out.skipped.push(SkippedFile {
                    path: format!("source {id}"),
                    error: e.message,
                }),
            }
        }
        Ok(out)
    }

    /// Waits until a job is done or failed, or the timeout passes, and
    /// returns its status then. An unknown job reads as failed.
    pub fn wait(&self, job: JobId, timeout: Duration) -> JobStatus {
        let jobs = self.jobs();
        let deadline = Instant::now() + timeout;
        let mut st = jobs.lock();
        loop {
            let Some(status) = st.statuses.iter().find(|s| s.id == job).cloned() else {
                let mut s = new_status(job, JobKind::Refresh);
                s.state = JobState::Failed;
                s.error = Some(format!("no library job {job}"));
                return s;
            };
            let left = deadline.saturating_duration_since(Instant::now());
            if matches!(status.state, JobState::Done | JobState::Failed) || left.is_zero() {
                return status;
            }
            st = jobs
                .changed
                .wait_timeout(st, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}
