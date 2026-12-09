//! Undo/redo history built from recorded changes.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, ErrorCode};
use serde_json::Value;

use crate::model::{Change, Direction, Document, Target};

/// Who initiated an action. Shown in the history and used to undo an
/// agent's session as a whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Origin {
    Human,
    Agent { session: String },
    Plugin { id: String },
}

/// One undo step.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Transaction {
    pub label: String,
    pub origin: Origin,
    pub changes: Vec<Change>,
    #[serde(skip)]
    seq: u64,
}

/// What "revert everything agents did" would touch.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct RevertPlan {
    /// Agent steps in the undo history.
    pub steps: usize,
    /// Everything those steps changed.
    pub targets: Vec<Target>,
    /// Targets the person (or a plugin) changed again after the agent.
    pub conflicts: Vec<Target>,
}

/// Agent edits found in the undo history.
pub(crate) struct AgentEdits {
    pub steps: usize,
    /// Each agent-changed target with its value before the first agent change.
    pub first: Vec<(Target, Option<Value>)>,
    pub conflicts: Vec<Target>,
}

/// Undo/redo stacks plus at most one open transaction.
#[derive(Debug)]
pub struct History {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    open: Option<Transaction>,
    next_seq: u64,
    /// Sequence number of the undo-stack top at the last save (0 = empty
    /// stack). `None` means the saved state is no longer reachable.
    saved: Option<u64>,
}

impl History {
    fn top_seq(&self) -> u64 {
        self.undo.last().map_or(0, |t| t.seq)
    }

    fn new_transaction(&mut self, label: &str, origin: Origin) -> Transaction {
        self.next_seq += 1;
        Transaction {
            label: label.to_string(),
            origin,
            changes: Vec::new(),
            seq: self.next_seq,
        }
    }

    fn push_undo(&mut self, t: Transaction) {
        if let Some(saved) = self.saved
            && self.redo.iter().any(|r| r.seq == saved)
        {
            self.saved = None;
        }
        self.redo.clear();
        self.undo.push(t);
    }

    /// Records the changes of one command. Appends to the open transaction if
    /// there is one, otherwise forms its own undo step. Empty changes are ignored.
    pub fn record(&mut self, label: &str, origin: Origin, changes: Vec<Change>) {
        if changes.is_empty() {
            return;
        }
        if let Some(open) = self.open.as_mut() {
            open.changes.extend(changes);
            return;
        }
        let mut t = self.new_transaction(label, origin);
        t.changes = changes;
        self.push_undo(t);
    }

    pub fn begin(&mut self, label: &str, origin: Origin) -> Result<(), CoreError> {
        if self.open.is_some() {
            return Err(transaction_open());
        }
        self.open = Some(self.new_transaction(label, origin));
        Ok(())
    }

    pub fn commit(&mut self) -> Result<(), CoreError> {
        let t = self.open.take().ok_or_else(no_transaction)?;
        if !t.changes.is_empty() {
            self.push_undo(t);
        }
        Ok(())
    }

    /// Reverts and discards the open transaction; returns what it touched.
    pub fn rollback(&mut self, doc: &mut Document) -> Result<Vec<Target>, CoreError> {
        let t = self.open.take().ok_or_else(no_transaction)?;
        for c in t.changes.iter().rev() {
            doc.apply(c, Direction::Backward)?;
        }
        Ok(t.changes.into_iter().map(|c| c.target).collect())
    }

    pub fn undo(&mut self, doc: &mut Document) -> Result<&Transaction, CoreError> {
        if self.open.is_some() {
            return Err(transaction_open());
        }
        let t = self
            .undo
            .pop()
            .ok_or_else(|| CoreError::new(ErrorCode::NothingToUndo, "nothing to undo"))?;
        for c in t.changes.iter().rev() {
            doc.apply(c, Direction::Backward)?;
        }
        self.redo.push(t);
        Ok(self.redo.last().expect("just pushed"))
    }

    pub fn redo(&mut self, doc: &mut Document) -> Result<&Transaction, CoreError> {
        if self.open.is_some() {
            return Err(transaction_open());
        }
        let t = self
            .redo
            .pop()
            .ok_or_else(|| CoreError::new(ErrorCode::NothingToRedo, "nothing to redo"))?;
        for c in &t.changes {
            doc.apply(c, Direction::Forward)?;
        }
        self.undo.push(t);
        Ok(self.undo.last().expect("just pushed"))
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|t| t.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|t| t.label.as_str())
    }

    /// Who opened the current transaction, if one is open.
    pub fn open_origin(&self) -> Option<&Origin> {
        self.open.as_ref().map(|t| &t.origin)
    }

    pub fn undo_origin(&self) -> Option<&Origin> {
        self.undo.last().map(|t| &t.origin)
    }

    pub fn redo_origin(&self) -> Option<&Origin> {
        self.redo.last().map(|t| &t.origin)
    }

    pub fn transaction_open(&self) -> bool {
        self.open.is_some()
    }

    /// Agent-changed targets with their value before the first agent change,
    /// plus the targets changed again later by someone else.
    pub(crate) fn pre_agent_values(&self) -> AgentEdits {
        let mut steps = 0;
        let mut first: Vec<(Target, Option<Value>)> = Vec::new();
        let mut conflicts: Vec<Target> = Vec::new();
        for t in &self.undo {
            let by_agent = matches!(t.origin, Origin::Agent { .. });
            steps += usize::from(by_agent);
            for c in &t.changes {
                let seen = first.iter().any(|(target, _)| *target == c.target);
                if by_agent && !seen {
                    first.push((c.target.clone(), c.before.clone()));
                } else if !by_agent && seen && !conflicts.contains(&c.target) {
                    conflicts.push(c.target.clone());
                }
            }
        }
        AgentEdits {
            steps,
            first,
            conflicts,
        }
    }

    pub fn agent_revert_plan(&self) -> RevertPlan {
        let edits = self.pre_agent_values();
        RevertPlan {
            steps: edits.steps,
            targets: edits.first.into_iter().map(|(t, _)| t).collect(),
            conflicts: edits.conflicts,
        }
    }

    /// True when the document differs from the last saved (or initial) state.
    pub fn is_dirty(&self) -> bool {
        let pending = self.open.as_ref().is_some_and(|t| !t.changes.is_empty());
        pending || self.saved != Some(self.top_seq())
    }

    pub fn mark_saved(&mut self) {
        self.saved = Some(self.top_seq());
    }

    /// Forgets all history; the current document counts as saved.
    pub fn clear(&mut self) {
        *self = Self {
            next_seq: self.next_seq,
            ..Self::default()
        };
    }
}

/// The undo/redo history as plain data, for moving a project to another
/// IDraft process. It never holds an open transaction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistorySnapshot {
    undo: Vec<StepSnapshot>,
    redo: Vec<StepSnapshot>,
    next_seq: u64,
    saved: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StepSnapshot {
    label: String,
    origin: Origin,
    changes: Vec<Change>,
    seq: u64,
}

impl From<&Transaction> for StepSnapshot {
    fn from(t: &Transaction) -> Self {
        Self {
            label: t.label.clone(),
            origin: t.origin.clone(),
            changes: t.changes.clone(),
            seq: t.seq,
        }
    }
}

impl From<StepSnapshot> for Transaction {
    fn from(s: StepSnapshot) -> Self {
        Self {
            label: s.label,
            origin: s.origin,
            changes: s.changes,
            seq: s.seq,
        }
    }
}

impl History {
    /// The closed steps. Roll back an open transaction before calling this.
    pub fn snapshot(&self) -> HistorySnapshot {
        HistorySnapshot {
            undo: self.undo.iter().map(Into::into).collect(),
            redo: self.redo.iter().map(Into::into).collect(),
            next_seq: self.next_seq,
            saved: self.saved,
        }
    }

    pub fn from_snapshot(s: HistorySnapshot) -> Self {
        Self {
            undo: s.undo.into_iter().map(Into::into).collect(),
            redo: s.redo.into_iter().map(Into::into).collect(),
            open: None,
            next_seq: s.next_seq,
            saved: s.saved,
        }
    }
}

impl Default for History {
    fn default() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            open: None,
            next_seq: 0,
            saved: Some(0),
        }
    }
}

fn transaction_open() -> CoreError {
    CoreError::new(
        ErrorCode::TransactionOpen,
        "a transaction is open; commit or roll it back first",
    )
}

fn no_transaction() -> CoreError {
    CoreError::new(ErrorCode::NoTransaction, "no transaction is open")
}
