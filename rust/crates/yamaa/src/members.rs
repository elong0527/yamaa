//! The members of a project run built at once (#4193). Members whose inputs
//! read no other member's artifact build together, each on a thread of its
//! own, and a member that reads another's artifact starts once that
//! producer has finished. The calling thread publishes every member in run
//! order, so the outcome, its issues, its reports and the progress events
//! are those of a run that builds one member at a time.
//!
//! - **Threads.** The members building at once and their partitions share
//!   the engine's partition threads: a member starts while a thread is free,
//!   and its partitions take an equal share of the free threads among the
//!   members ready to start, at least one, so they never hold more than
//!   those threads.
//! - **Progress.** A member on a thread reports its events to a reporter of
//!   its own, which keeps them; the calling thread reports them to the
//!   operation's callback as it publishes the member, in run order, so the
//!   callback runs on the calling thread alone.
//! - **Project functions.** A member whose specification calls a project
//!   function compiles on a thread, which hands its plan back; the calling
//!   thread runs it in its turn, so its activation and calls run on the
//!   calling thread (FUNC-8).
//! - **Cancellation.** The calling thread alone polls the operation's
//!   token, whose probe a host answers on its own thread: at least every
//!   [`POLL`] while it waits, and, as a run on one thread does, before it
//!   publishes each member and once it has reported a member's events, so
//!   a callback that cancels the run hears of no later member. A cancelled
//!   run keeps nothing.
//! - **Panics.** A member's thread that panics stops the members after it
//!   and starts none after it; its panic is held in its turn and raised on
//!   the calling thread when the members before it are published, as a run
//!   on one thread would raise it.

use std::any::Any;
use std::cell::RefCell;
use std::num::NonZeroUsize;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

use yamaa_adapters::file_resources::HeldArtifacts;

use crate::api::{Admission, Node, Plans};
use crate::cancel::{CancellationToken, Cancelled};
use crate::engine::{Build, Engine};
use crate::internal::RunInputs;
use crate::outcome::Member;
use crate::plan::Plan;
use crate::progress::{Measured, ProgressEvent, Reporter};

const POLL: Duration = Duration::from_millis(10);

enum Sent {
    Built {
        build: Box<Build>,
        compiled: Option<Plan>,
        events: Vec<ProgressEvent>,
    },
    /// The plan of a member whose run calls project functions, which the
    /// calling thread runs.
    Host {
        plan: Plan,
        compiled: bool,
        measured: Measured,
        events: Vec<ProgressEvent>,
    },
    Cancelled,
    Panicked(Box<dyn Any + Send>),
}

enum Slot {
    Waiting,
    Ready,
    Running,
    Done(Sent),
    Published,
    /// Stopped after a member before it panicked; never published.
    Stopped,
}

enum Ended {
    Published,
    Cancelled,
    Panicked(Box<dyn Any + Send>),
}

struct Schedule {
    slots: Vec<Slot>,
    /// Whether each member completed, with an artifact; none until known.
    completed: Vec<Option<bool>>,
    held: HeldArtifacts,
    /// The threads of the budget no member holds.
    free: usize,
    members: Vec<Member>,
    /// The plans the published members compiled, by position, which the
    /// holder keeps once the run ends uncancelled.
    compiled: Vec<(usize, Plan)>,
    /// The earliest member whose thread panicked, if any.
    panicked: Option<usize>,
}

/// Once dropped, as a scope ends or unwinds, it stops every member still
/// building.
struct Stops(RefCell<Vec<Option<CancellationToken>>>);

impl Stops {
    fn start(&self, position: usize, token: &CancellationToken) -> CancellationToken {
        let follower = token.follower();
        self.0.borrow_mut()[position] = Some(follower.clone());
        follower
    }

    fn after(&self, position: usize) {
        for follower in self.0.borrow().iter().skip(position + 1).flatten() {
            follower.cancel();
        }
    }
}

impl Drop for Stops {
    fn drop(&mut self) {
        for follower in self.0.borrow().iter().flatten() {
            follower.cancel();
        }
    }
}

pub(crate) fn build(
    engine: &Engine,
    nodes: &[Node<'_>],
    plans: &Plans,
    reporter: &Reporter,
    token: &CancellationToken,
    threads: NonZeroUsize,
) -> Result<Vec<Member>, Cancelled> {
    let mut schedule = Schedule {
        slots: nodes.iter().map(|_| Slot::Waiting).collect(),
        completed: vec![None; nodes.len()],
        held: HeldArtifacts::new(),
        free: threads.get(),
        members: Vec::with_capacity(nodes.len()),
        compiled: Vec::new(),
        panicked: None,
    };
    let (sender, receiver) = mpsc::channel::<(usize, usize, Sent)>();
    let ended = std::thread::scope(|scope| {
        // Dropped before the scope joins the threads, so they stop first.
        let stops = Stops(RefCell::new(vec![None; nodes.len()]));
        loop {
            schedule.admit(engine, nodes);
            match schedule.publish(engine, nodes, reporter, token) {
                Ok(true) => break Ended::Published,
                Ok(false) => {}
                Err(ended) => break ended,
            }
            for (position, share) in schedule.dispatch() {
                let (node, sender) = (&nodes[position], sender.clone());
                let stop = stops.start(position, token);
                let held = Arc::new(schedule.held.clone());
                scope.spawn(move || {
                    let sent = catch_unwind(AssertUnwindSafe(|| {
                        on_thread(engine, node, plans, reporter, held, share, &stop)
                    }))
                    .unwrap_or_else(Sent::Panicked);
                    // The calling thread stops listening only once it ends.
                    let _ = sender.send((position, share.get(), sent));
                });
            }
            match receiver.recv_timeout(POLL) {
                Ok((position, share, sent)) => {
                    if let Some(ended) = schedule.receive(nodes, &stops, (position, share), sent) {
                        break ended;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => unreachable!("the calling thread sends too"),
            }
        }
    });
    match ended {
        Ended::Published => {
            for (position, plan) in schedule.compiled {
                let node = &nodes[position];
                engine.keep(plans, &node.request, node.plan.clone(), &plan);
            }
            Ok(schedule.members)
        }
        Ended::Cancelled => Err(Cancelled),
        Ended::Panicked(payload) => resume_unwind(payload),
    }
}

fn on_thread(
    engine: &Engine,
    node: &Node<'_>,
    plans: &Plans,
    reporter: &Reporter,
    held: Arc<HeldArtifacts>,
    threads: NonZeroUsize,
    token: &CancellationToken,
) -> Sent {
    if token.is_cancelled() {
        return Sent::Cancelled;
    }
    let (deferred, heard) = reporter.deferred();
    let observed = deferred.observe(node.observed_name());
    let (plan, compiled) = engine.plan_reusing(plans, &node.request, node.plan.as_ref(), &observed);
    if plan.calls_functions(engine.shared()) {
        return Sent::Host {
            plan,
            compiled,
            measured: observed.measured().clone(),
            events: heard.take(),
        };
    }
    let build = plan.run_through(
        engine.shared(),
        RunInputs {
            held: Some(held),
            frames: node.request.inputs.cloned().unwrap_or_default(),
            threads: Some(threads),
        },
        &observed,
        token,
    );
    match Engine::finish(build, &plan, &node.request, &observed, token) {
        Ok(build) => Sent::Built {
            build: Box::new(build),
            compiled: compiled.then_some(plan),
            events: heard.take(),
        },
        Err(Cancelled) => Sent::Cancelled,
    }
}

impl Schedule {
    fn admit(&mut self, engine: &Engine, nodes: &[Node<'_>]) {
        for (position, node) in nodes.iter().enumerate() {
            if !matches!(self.slots[position], Slot::Waiting) {
                continue;
            }
            match node.admission(position, |producer| self.completed[producer]) {
                Admission::Waiting => {}
                Admission::Builds => self.slots[position] = Slot::Ready,
                Admission::Refused(issues) => {
                    let build = node.refused_build(engine, issues);
                    self.finished(nodes, position, &build);
                    self.slots[position] = Slot::Done(Sent::Built {
                        build: Box::new(build),
                        compiled: None,
                        events: Vec::new(),
                    });
                }
            }
        }
    }

    fn finished(&mut self, nodes: &[Node<'_>], position: usize, build: &Build) {
        let artifact = build.artifact();
        self.completed[position] = Some(artifact.is_some());
        if let (Some(bytes), Some((producer, location))) = (artifact, &nodes[position].artifact) {
            self.held.insert(producer.clone(), location.clone(), bytes);
        }
    }

    /// The members that start now, each with its share of the free
    /// threads: an equal share among the members ready to start, at least
    /// one, in run order while a thread is free. None after a member whose
    /// thread panicked starts.
    fn dispatch(&mut self) -> Vec<(usize, NonZeroUsize)> {
        let before = self.panicked.unwrap_or(self.slots.len());
        let mut ready = self.slots[..before]
            .iter()
            .filter(|slot| matches!(slot, Slot::Ready))
            .count();
        let mut started = Vec::new();
        for (position, slot) in self.slots[..before].iter_mut().enumerate() {
            if self.free == 0 || ready == 0 {
                break;
            }
            if !matches!(slot, Slot::Ready) {
                continue;
            }
            let share = (self.free / ready).max(1);
            self.free -= share;
            ready -= 1;
            *slot = Slot::Running;
            started.push((
                position,
                NonZeroUsize::new(share).expect("a share is one or more"),
            ));
        }
        started
    }

    /// A cancelled thread ends the run, unless a member before it panicked,
    /// which stopped it; a panicked thread stops the members after it, and
    /// its panic waits for its turn.
    fn receive(
        &mut self,
        nodes: &[Node<'_>],
        stops: &Stops,
        (position, share): (usize, usize),
        sent: Sent,
    ) -> Option<Ended> {
        self.free += share;
        match sent {
            Sent::Cancelled if self.panicked.is_some_and(|panicked| panicked < position) => {
                self.slots[position] = Slot::Stopped;
                return None;
            }
            Sent::Cancelled => return Some(Ended::Cancelled),
            Sent::Panicked(_) => {
                if self.panicked.is_none_or(|panicked| position < panicked) {
                    self.panicked = Some(position);
                    stops.after(position);
                }
            }
            Sent::Built { ref build, .. } => self.finished(nodes, position, build),
            Sent::Host { .. } => {}
        }
        self.slots[position] = Slot::Done(sent);
        None
    }

    /// Publish the members that are done, in run order: true once every
    /// member to publish is published, which is none after the progress
    /// callback failed.
    fn publish(
        &mut self,
        engine: &Engine,
        nodes: &[Node<'_>],
        reporter: &Reporter,
        token: &CancellationToken,
    ) -> Result<bool, Ended> {
        let mut position = self.members.len();
        while position < nodes.len() {
            let node = &nodes[position];
            if token.is_cancelled() {
                return Err(Ended::Cancelled);
            }
            // A failed callback publishes no later member, whether or not it
            // is done, so the run stops starting members at once.
            if reporter.failed() {
                return Ok(true);
            }
            let ready = match &self.slots[position] {
                Slot::Done(Sent::Host { .. }) => self.free > 0,
                Slot::Done(_) => true,
                _ => false,
            };
            if !ready {
                return Ok(false);
            }
            let Slot::Done(sent) = std::mem::replace(&mut self.slots[position], Slot::Published)
            else {
                unreachable!("a member to publish is done");
            };
            let build = match sent {
                Sent::Built {
                    build,
                    compiled,
                    events,
                } => {
                    reporter.replay(events);
                    self.compiled.extend(compiled.map(|plan| (position, plan)));
                    if token.is_cancelled() {
                        return Err(Ended::Cancelled);
                    }
                    *build
                }
                Sent::Host {
                    plan,
                    compiled,
                    measured,
                    events,
                } => {
                    reporter.replay(events);
                    if token.is_cancelled() {
                        return Err(Ended::Cancelled);
                    }
                    let build = self
                        .on_calling_thread(engine, node, &plan, reporter.resume(measured), token)
                        .map_err(|Cancelled| Ended::Cancelled)?;
                    if compiled {
                        self.compiled.push((position, plan));
                    }
                    self.finished(nodes, position, &build);
                    build
                }
                Sent::Panicked(payload) => return Err(Ended::Panicked(payload)),
                Sent::Cancelled => unreachable!("a cancelled member ended the run"),
            };
            self.members.push(node.member(build));
            position += 1;
        }
        Ok(true)
    }

    fn on_calling_thread(
        &mut self,
        engine: &Engine,
        node: &Node<'_>,
        plan: &Plan,
        observed: crate::progress::Observed<'_>,
        token: &CancellationToken,
    ) -> Result<Build, Cancelled> {
        self.free -= 1;
        let build = plan.run_through(
            engine.shared(),
            RunInputs {
                held: Some(Arc::new(self.held.clone())),
                frames: node.request.inputs.cloned().unwrap_or_default(),
                threads: Some(NonZeroUsize::MIN),
            },
            &observed,
            token,
        );
        self.free += 1;
        Engine::finish(build, plan, &node.request, &observed, token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The split of the threads: in run order, while a thread is free, each
    /// member ready to start takes the free threads divided by the members
    /// still ready, rounded down, at least one. The expected shares are
    /// worked by hand from that rule.
    #[test]
    fn members_ready_at_once_share_the_free_threads_at_least_one_each() {
        for (free, ready, expected) in [
            (4, 1, vec![4]),
            (4, 3, vec![1, 1, 2]),
            (4, 9, vec![1, 1, 1, 1]),
            (8, 3, vec![2, 3, 3]),
            (1, 2, vec![1]),
            (0, 2, vec![]),
        ] {
            let mut schedule = Schedule {
                slots: (0..ready).map(|_| Slot::Ready).collect(),
                completed: vec![None; ready],
                held: HeldArtifacts::new(),
                free,
                members: Vec::new(),
                compiled: Vec::new(),
                panicked: None,
            };
            let shares = schedule
                .dispatch()
                .into_iter()
                .map(|(_, share)| share.get())
                .collect::<Vec<_>>();
            let label = format!("{free} free threads, {ready} members ready");
            assert_eq!(shares, expected, "{label}");
            assert_eq!(
                schedule.free,
                free - expected.iter().sum::<usize>(),
                "{label}: the threads left free"
            );
        }
    }

    fn states(schedule: &Schedule) -> Vec<&'static str> {
        schedule
            .slots
            .iter()
            .map(|slot| match slot {
                Slot::Waiting => "waiting",
                Slot::Ready => "ready",
                Slot::Running => "running",
                Slot::Done(Sent::Panicked(_)) => "panicked",
                Slot::Done(_) => "done",
                Slot::Published => "published",
                Slot::Stopped => "stopped",
            })
            .collect()
    }

    /// The panic rule the module states: a member's panic is held in its
    /// slot, the members after it that started are stopped, and none after
    /// it starts; a member after it that comes back cancelled is stopped,
    /// not a cancelled run, and one before it still ends the run cancelled.
    #[test]
    fn a_panicked_member_waits_for_its_turn_and_stops_the_members_after_it() {
        let token = CancellationToken::new();
        let stops = Stops(RefCell::new(vec![None; 4]));
        let followers = (0..3)
            .map(|position| stops.start(position, &token))
            .collect::<Vec<_>>();
        let mut schedule = Schedule {
            slots: vec![Slot::Running, Slot::Running, Slot::Running, Slot::Ready],
            completed: vec![None; 4],
            held: HeldArtifacts::new(),
            free: 1,
            members: Vec::new(),
            compiled: Vec::new(),
            panicked: None,
        };
        let ended = schedule.receive(&[], &stops, (1, 1), Sent::Panicked(Box::new("panic")));
        assert!(ended.is_none(), "a panic ends nothing on arrival");
        assert_eq!(
            followers
                .iter()
                .map(CancellationToken::is_cancelled)
                .collect::<Vec<_>>(),
            [false, false, true],
            "the members stopped"
        );
        assert_eq!(
            schedule.dispatch(),
            [],
            "the members that start after the panic"
        );
        let ended = schedule.receive(&[], &stops, (2, 1), Sent::Cancelled);
        assert!(
            ended.is_none(),
            "a member stopped after the panic ends nothing"
        );
        assert_eq!(
            states(&schedule),
            ["running", "panicked", "stopped", "ready"],
            "the slots after the panic"
        );
        let ended = schedule.receive(&[], &stops, (0, 1), Sent::Cancelled);
        assert!(
            matches!(ended, Some(Ended::Cancelled)),
            "a member before the panic that comes back cancelled"
        );
    }
}
