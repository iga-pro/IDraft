//! One engine per process, shared by the window, MCP and headless mode.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use idraft_core::engine::{CommandInfo, Engine, EngineState, ExecOutput};
use idraft_core::history::Origin;
use idraft_core::{CoreError, ErrorCode, Target};
use serde::Serialize;
use serde_json::Value;

use crate::activity::{Activity, ActivityEntry};

/// An agent transaction is rolled back after this long without requests
/// from its owner.
pub const AGENT_IDLE_TIMEOUT: Duration = Duration::from_secs(300);
const WATCHDOG_PERIOD: Duration = Duration::from_secs(5);

/// Sent to listeners after every command and abort, whoever ran it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EngineEvent {
    pub origin: Origin,
    pub command: String,
    pub ok: bool,
    pub error: Option<CoreError>,
    pub changed: Vec<Target>,
    pub state: EngineState,
    /// The feed entry recorded for an agent's call; `None` otherwise.
    pub activity: Option<ActivityEntry>,
}

fn moved() -> CoreError {
    CoreError::new(
        ErrorCode::Busy,
        "IDraft is moving this project to its window; call again in a moment",
    )
}

type Listener = Arc<dyn Fn(&EngineEvent) + Send + Sync>;

struct Inner {
    engine: Mutex<Engine>,
    listeners: Mutex<Vec<Listener>>,
    activity: Activity,
    /// Set once the project moved to another IDraft ([`SharedEngine::hand_over`]).
    closed: AtomicBool,
}

/// Cheap to clone handle to the process's engine.
#[derive(Clone)]
pub struct SharedEngine {
    inner: Arc<Inner>,
}

impl SharedEngine {
    pub fn new(engine: Engine) -> Self {
        Self {
            inner: Arc::new(Inner {
                engine: Mutex::new(engine),
                listeners: Mutex::new(Vec::new()),
                activity: Activity::default(),
                closed: AtomicBool::new(false),
            }),
        }
    }

    fn engine(&self) -> std::sync::MutexGuard<'_, Engine> {
        self.inner.engine.lock().expect("engine lock poisoned")
    }

    /// Runs a registry command and tells every listener about it.
    pub fn execute(
        &self,
        id: &str,
        params: Value,
        origin: Origin,
    ) -> Result<ExecOutput, CoreError> {
        let (wall, mono) = (SystemTime::now(), Instant::now());
        let (result, state) = {
            let mut engine = self.engine();
            if self.inner.closed.load(Ordering::SeqCst) {
                return Err(moved());
            }
            let result = engine.execute(id, params.clone(), origin.clone());
            (result, engine.state())
        };
        let activity = if let Origin::Agent { session } = &origin {
            Some(self.inner.activity.record(
                ActivityEntry {
                    at_ms: 0,
                    client: session.clone(),
                    tool: id.to_string(),
                    params,
                    ok: result.is_ok(),
                    error_code: result.as_ref().err().map(|e| e.code.as_str().to_string()),
                },
                wall,
                mono,
            ))
        } else {
            None
        };
        self.emit(&EngineEvent {
            origin,
            command: id.to_string(),
            ok: result.is_ok(),
            error: result.as_ref().err().cloned(),
            changed: result
                .as_ref()
                .map(|o| o.changed.clone())
                .unwrap_or_default(),
            state,
            activity,
        });
        result
    }

    pub fn state(&self) -> EngineState {
        self.engine().state()
    }

    /// Gives the open project, with its undo history, to the IDraft window
    /// (see [`Engine::export_session`]). Every later command is refused, so
    /// nothing is changed here that the window would not see.
    pub fn hand_over(&self) -> Value {
        let mut engine = self.engine();
        self.inner.closed.store(true, Ordering::SeqCst);
        engine.export_session()
    }

    /// Takes over a project handed over by a background IDraft and tells
    /// every listener. Refused while a project is open here.
    pub fn take_over(&self, session: Value) -> Result<(), CoreError> {
        let state = {
            let mut engine = self.engine();
            engine.import_session(session)?;
            engine.state()
        };
        self.emit(&EngineEvent {
            origin: Origin::Human,
            command: "take_over".into(),
            ok: true,
            error: None,
            changed: Vec::new(),
            state,
            activity: None,
        });
        Ok(())
    }

    pub fn commands(&self) -> Vec<CommandInfo> {
        self.engine().commands()
    }

    pub fn activity(&self) -> &Activity {
        &self.inner.activity
    }

    /// The person's "abort" button: rolls back the open transaction.
    pub fn abort_transaction(&self) -> Result<(), CoreError> {
        self.abort_as(Origin::Human)
    }

    fn abort_as(&self, origin: Origin) -> Result<(), CoreError> {
        let (changed, state) = {
            let mut engine = self.engine();
            let changed = engine.abort_transaction()?;
            (changed, engine.state())
        };
        self.emit(&EngineEvent {
            origin,
            command: "abort_transaction".into(),
            ok: true,
            error: None,
            changed,
            state,
            activity: None,
        });
        Ok(())
    }

    /// Calls `f` after every command and abort, outside the engine lock.
    pub fn subscribe(&self, f: impl Fn(&EngineEvent) + Send + Sync + 'static) {
        self.inner
            .listeners
            .lock()
            .expect("listener lock poisoned")
            .push(Arc::new(f));
    }

    fn emit(&self, event: &EngineEvent) {
        let listeners = self
            .inner
            .listeners
            .lock()
            .expect("listener lock poisoned")
            .clone();
        for l in listeners {
            l(event);
        }
    }

    /// Rolls back an agent's transaction if that agent has been silent for
    /// [`AGENT_IDLE_TIMEOUT`] at `now`.
    pub fn watchdog_tick(&self, now: Instant) {
        // Check and abort under one lock so a request arriving in between
        // cannot lose its transaction.
        let (owner, changed, state) = {
            let mut engine = self.engine();
            let owner = engine.state().transaction_owner;
            let Some(Origin::Agent { session }) = &owner else {
                return;
            };
            let idle = self
                .inner
                .activity
                .last_seen(session)
                .is_none_or(|seen| now.saturating_duration_since(seen) >= AGENT_IDLE_TIMEOUT);
            if !idle {
                return;
            }
            let Ok(changed) = engine.abort_transaction() else {
                return;
            };
            (owner.expect("matched above"), changed, engine.state())
        };
        self.emit(&EngineEvent {
            origin: owner,
            command: "abort_transaction".into(),
            ok: true,
            error: None,
            changed,
            state,
            activity: None,
        });
    }

    /// Runs [`Self::watchdog_tick`] every 5 seconds on the current runtime.
    pub fn spawn_watchdog(&self) -> tokio::task::JoinHandle<()> {
        let this = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(WATCHDOG_PERIOD);
            loop {
                tick.tick().await;
                this.watchdog_tick(Instant::now());
            }
        })
    }
}
