//! Partitions derived at once (#4193): the calling thread hands each
//! partition in order to one of a bounded set of scoped threads, then takes
//! the runs back in partition order.
//!
//! A partition's run depends on the partitions before it only through the
//! mark it stops at: the earliest mark an earlier partition failed at. A
//! thread runs each partition under the earliest failure known when the
//! partition was handed out, which is never earlier than the serial run's
//! limit. Taking the runs back in order, the calling thread keeps a run that
//! is the serial run's ([`Part::holds_under`]), and runs again on its own a
//! partition whose run went past it. A run that failed comes back without its
//! failure, which may hold a host's error that never leaves the thread that
//! raised it, and the calling thread runs that partition again to find it.
//!
//! The calling thread alone reports progress and polls the cancellation
//! probe, which a host answers only on its own thread; once the probe answers
//! true it stops every thread's run, which polls a flag at the checkpoints the
//! serial run polls the probe at. Only the first partition's run can fail at
//! its first mark, before it reads a record, after which the serial run
//! decodes no other partition: so no other partition is decoded until that
//! run has entered its second mark.

use super::{
    plain, Derived, Fail, Failure, Part, Placement, ResolvedPlan, Run, Shared, SharedDecode, Work,
};
use crate::dataset::execution::{ExecutionError, ExecutionEvent};
use crate::function_invocation::NoFunctions;
use crate::table::{TableAccess, TableSchema};
use std::convert::Infallible;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const POLL: Duration = Duration::from_millis(10);

type Moved<'t, E> = Box<dyn TableAccess<Error = E> + Send + Sync + 't>;

enum Handed<'t, E> {
    Decoded(Moved<'t, E>),
    Records(Range<usize>),
}

type Decoding<'d, T> = (Option<&'d SharedDecode<'d, T>>, &'d TableSchema);

struct Job<'t, E> {
    index: usize,
    handed: Handed<'t, E>,
    placement: Placement,
    opened: Option<Arc<AtomicBool>>,
}

enum Sent {
    /// The run, without its failure, and whether it failed.
    Ran(Box<Part<Infallible>>, bool),
    Cancelled,
    Undecoded,
}

struct Ran {
    index: usize,
    limit: usize,
    part: Sent,
}

enum Slot<T> {
    Ran(usize, Sent),
    Held(T),
}

impl<E> Part<E> {
    fn sent(self) -> (Box<Part<Infallible>>, bool) {
        let failed = self.failure.is_some();
        let part = Box::new(Part {
            records: self.records,
            frame: self.frame,
            blocks: self.blocks,
            published: self.published,
            templates: self.templates,
            checked: self.checked,
            marks: self.marks,
            counts: self.counts,
            dates: self.dates,
            key_groups: self.key_groups,
            failure: None,
        });
        (part, failed)
    }
}

impl Part<Infallible> {
    fn received<E>(self: Box<Self>) -> Part<E> {
        Part {
            records: self.records,
            frame: self.frame,
            blocks: self.blocks,
            published: self.published,
            templates: self.templates,
            checked: self.checked,
            marks: self.marks,
            counts: self.counts,
            dates: self.dates,
            key_groups: self.key_groups,
            failure: None,
        }
    }
}

#[derive(Clone, Copy)]
enum Halt {
    Undecoded(usize),
    Schema(usize),
}

struct Coordinator<'c, 't, T, E> {
    work: Work<'c, T>,
    jobs: mpsc::Sender<Job<'t, E>>,
    ran: mpsc::Receiver<Ran>,
    threads: usize,
    slots: Vec<Option<Slot<T>>>,
    parts: Vec<Part<E>>,
    failure: Failure,
    handed: usize,
    running: usize,
    opened: Arc<AtomicBool>,
    halt: Option<Halt>,
}

impl<T, E> Coordinator<'_, '_, T, E> {
    fn limit(&self) -> usize {
        self.failure.map_or(usize::MAX, |(_, mark)| mark)
    }

    fn open(&self) -> bool {
        self.handed != 1
            || self.opened.load(Ordering::Acquire)
            || matches!(self.slots[0], Some(Slot::Ran(..)))
            || !self.parts.is_empty()
    }

    fn keep(&mut self, index: usize, part: Part<E>) {
        if let Some(mark) = part.failed_at() {
            self.failure = Some((index, mark));
        }
        self.parts.push(part);
    }
}

impl ResolvedPlan {
    pub(super) fn derive_concurrently<T: TableAccess>(
        &self,
        outer: &mut Run<'_, '_, T::Error>,
        work: Work<'_, T>,
        (secondary, threads): (&Shared<'_, T::Error>, usize),
        observer: &mut dyn FnMut(ExecutionEvent),
    ) -> Result<Derived<T::Error>, Fail<T::Error>> {
        let stop = AtomicBool::new(false);
        let (jobs, queue) = mpsc::channel();
        let queue = Mutex::new(queue);
        let (done, ran) = mpsc::channel();
        let decoding = (work.shared, work.schema);
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..threads)
                .map(|_| {
                    let done = done.clone();
                    let (queue, stop) = (&queue, &stop);
                    scope.spawn(move || {
                        self.derive_handed_out(queue, &done, (secondary, decoding), stop);
                    })
                })
                .collect();
            drop(done);
            let partitions = work.ranges.len();
            let coordinator = Coordinator {
                work,
                jobs,
                ran,
                threads,
                slots: (0..partitions).map(|_| None).collect(),
                parts: Vec::with_capacity(partitions),
                failure: None,
                handed: 0,
                running: 0,
                opened: Arc::new(AtomicBool::new(false)),
                halt: None,
            };
            let ended = || workers.iter().any(|worker| worker.is_finished());
            let derived = self.coordinate(outer, coordinator, &ended, observer);
            // A run that ended early stops the partitions still running.
            stop.store(true, Ordering::Relaxed);
            for worker in workers {
                if let Err(panic) = worker.join() {
                    std::panic::resume_unwind(panic);
                }
            }
            derived
        })
    }

    fn derive_handed_out<T: TableAccess>(
        &self,
        queue: &Mutex<mpsc::Receiver<Job<'_, T::Error>>>,
        done: &mpsc::Sender<Ran>,
        (secondary, (decode, schema)): (&Shared<'_, T::Error>, Decoding<'_, T>),
        stop: &AtomicBool,
    ) {
        let secondary = plain(secondary);
        let stopped = || stop.load(Ordering::Relaxed);
        loop {
            let job = queue.lock().ok().and_then(|queue| queue.recv().ok());
            let Some(Job {
                index,
                handed,
                placement,
                opened,
            }) = job
            else {
                return;
            };
            let run = |table: &dyn TableAccess<Error = T::Error>| {
                let mut functions = NoFunctions::new();
                let part = self.run_partition(
                    (table, &secondary),
                    &mut functions,
                    &stopped,
                    (placement, opened),
                );
                part.map_or(Sent::Cancelled, |part| {
                    let (part, failed) = part.sent();
                    Sent::Ran(part, failed)
                })
            };
            let part = match handed {
                Handed::Decoded(table) => run(&*table),
                Handed::Records(_) if stopped() => Sent::Cancelled,
                Handed::Records(range) => match decode.and_then(|decode| decode(index, range)) {
                    Some(table) if table.schema() == schema => run(&table),
                    _ => Sent::Undecoded,
                },
            };
            let ran = Ran {
                index,
                limit: placement.limit,
                part,
            };
            if done.send(ran).is_err() {
                return;
            }
        }
    }

    /// Hand out the partitions in order, at most one more than there are
    /// threads at once. `ended` answers whether a thread has ended, which only
    /// a panic ends early.
    fn coordinate<'t, T: TableAccess + 't>(
        &self,
        outer: &mut Run<'_, '_, T::Error>,
        mut c: Coordinator<'_, 't, T, T::Error>,
        ended: &dyn Fn() -> bool,
        observer: &mut dyn FnMut(ExecutionEvent),
    ) -> Result<Derived<T::Error>, Fail<T::Error>> {
        let partitions = c.work.ranges.len();
        loop {
            if outer.stop_if_cancelled().is_err() {
                return Ok(None);
            }
            while let Some(slot) = c.slots.get_mut(c.parts.len()).and_then(Option::take) {
                let index = c.parts.len();
                match self.take(outer, &mut c, (index, slot), observer)? {
                    Some(part) => c.keep(index, part),
                    None => return Ok(None),
                }
            }
            if c.parts.len() == partitions {
                return Ok(Some((c.parts, c.failure)));
            }
            if let Some(halt) = c.halt {
                let (Halt::Undecoded(index) | Halt::Schema(index)) = halt;
                if index == c.parts.len() {
                    observer(ExecutionEvent::Partition {
                        number: index + 1,
                        records: c.work.ranges[index].len(),
                    });
                    return match halt {
                        Halt::Undecoded(_) => Ok(None),
                        Halt::Schema(_) => Err(Box::new(ExecutionError::SchemaMismatch)),
                    };
                }
            }
            if c.halt.is_none() && c.handed < partitions && c.running <= c.threads && c.open() {
                self.hand_out(outer, &mut c);
                continue;
            }
            match c.ran.recv_timeout(POLL) {
                Ok(Ran { index, limit, part }) => {
                    c.running -= 1;
                    c.slots[index] = Some(Slot::Ran(limit, part));
                }
                Err(RecvTimeoutError::Timeout) if !ended() => {}
                // A thread panicked: joining it raises the panic.
                Err(_) => return Ok(None),
            }
        }
    }

    fn take<T: TableAccess>(
        &self,
        outer: &mut Run<'_, '_, T::Error>,
        c: &mut Coordinator<'_, '_, T, T::Error>,
        (index, slot): (usize, Slot<T>),
        observer: &mut dyn FnMut(ExecutionEvent),
    ) -> Result<Option<Part<T::Error>>, Fail<T::Error>> {
        let range = c.work.ranges[index].clone();
        let limit = c.limit();
        if limit == 0 {
            return Ok(Some(self.passed(outer, range.start)));
        }
        observer(ExecutionEvent::Partition {
            number: index + 1,
            records: range.len(),
        });
        match slot {
            Slot::Ran(_, Sent::Cancelled) => Ok(None),
            Slot::Ran(used, Sent::Ran(part, false)) if part.holds_under(used, limit) => {
                Ok(Some(part.received()))
            }
            // A failure, which its thread keeps, is found again here, and so
            // is a run that went past the serial run's limit, and why a
            // partition did not decode on its thread.
            Slot::Ran(..) => self.decode_and_run(
                outer,
                &mut *c.work.decode,
                (c.work.schema, c.work.ranges),
                (index, limit),
            ),
            Slot::Held(table) => Ok(self.run_here(outer, &table, (range.start, index == 0, limit))),
        }
    }

    fn hand_out<'t, T: TableAccess + 't>(
        &self,
        outer: &Run<'_, '_, T::Error>,
        c: &mut Coordinator<'_, 't, T, T::Error>,
    ) {
        let index = c.handed;
        c.handed += 1;
        let range = c.work.ranges[index].clone();
        let limit = c.limit();
        if limit == 0 {
            let passed = Box::new(self.passed(outer, range.start));
            c.slots[index] = Some(Slot::Ran(0, Sent::Ran(passed, false)));
            return;
        }
        let placement = Placement {
            records: range.start,
            first: index == 0,
            limit,
            output_partition: outer.output_partition,
            publish: outer.publish,
        };
        let handed = match c.work.shared {
            Some(_) => Handed::Records(range),
            None => match Self::decode_to_move(c, index, range) {
                Some(table) => Handed::Decoded(table),
                None => return,
            },
        };
        let job = Job {
            index,
            handed,
            placement,
            opened: (index == 0).then(|| Arc::clone(&c.opened)),
        };
        // Every thread runs until the calling thread returns.
        if c.jobs.send(job).is_ok() {
            c.running += 1;
        }
    }

    fn decode_to_move<'t, T: TableAccess + 't>(
        c: &mut Coordinator<'_, 't, T, T::Error>,
        index: usize,
        range: Range<usize>,
    ) -> Option<Moved<'t, T::Error>> {
        let Some(table) = (c.work.decode)(index, range) else {
            c.halt = Some(Halt::Undecoded(index));
            return None;
        };
        if table.schema() != c.work.schema {
            c.halt = Some(Halt::Schema(index));
            return None;
        }
        match table.into_shared() {
            Ok(table) => Some(table),
            Err(table) => {
                c.slots[index] = Some(Slot::Held(table));
                None
            }
        }
    }
}
