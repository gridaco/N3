//! A queue that remembers what went through it.
//!
//! Intel's code hands its work to Metal and never asks how it ended, and neither does Apple's
//! code below it. What the card loses would come out as black or as old numbers. So every
//! piece of work that the queue makes is also kept here, until somebody asks how all of it
//! ended.
//!
//! An object of ours around the queue is not enough: Apple's code asks a piece of work for its
//! queue and gets the real one. So the real one is watched, in the way Apple's key-value
//! observing does it: it changes its class to one that only differs in what we need.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, ClassBuilder, MessageReceiver, Sel};
use objc2::sel;
use objc2_metal::MTLDevice;

use crate::Error;
use crate::metal::{Commands, Device, Handed, Queue};

pub(super) struct WatchedQueue(Retained<Queue>);

impl WatchedQueue {
    pub fn new(device: &Device) -> Result<Self, Error> {
        let queue = device
            .newCommandQueue()
            .ok_or(Error::OutOfMemory { what: "a queue" })?;
        let object: &AnyObject = queue.as_ref();
        let classes = Classes::of(object).ok_or_else(|| {
            Error::Unsupported("nobody can see what Metal's queues are doing".into())
        })?;
        // SAFETY: the new class is made from the old one, adds no memory, and its methods
        // answer what the old ones do. Nobody else has seen the queue yet.
        unsafe { AnyObject::set_class(object, classes.watched) };
        Ok(Self(queue))
    }

    /// The queue itself, for the libraries.
    pub fn raw(&self) -> &Queue {
        &self.0
    }

    /// Waits for all work since the last time, and says how it ended.
    pub fn end(&self) -> Result<(), Error> {
        let work = made().remove(&name(self.0.as_ref())).unwrap_or_default();
        work.iter().try_for_each(Handed::end)
    }
}

impl Drop for WatchedQueue {
    fn drop(&mut self) {
        // The next queue may get the same place in memory, and with it the same name.
        made().remove(&name(self.0.as_ref()));
    }
}

/// What each watched queue has made since somebody last asked, by the queue's name.
fn made() -> MutexGuard<'static, BTreeMap<usize, Vec<Handed>>> {
    static MADE: Mutex<BTreeMap<usize, Vec<Handed>>> = Mutex::new(BTreeMap::new());
    MADE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Objects have no name but their place in memory.
fn name(queue: &AnyObject) -> usize {
    (&raw const *queue).addr()
}

/// The class of Metal's queues, and ours that is made from it.
struct Classes {
    metal: &'static AnyClass,
    watched: &'static AnyClass,
}

static CLASSES: OnceLock<Option<Classes>> = OnceLock::new();

impl Classes {
    /// The classes for a new queue. There is one kind of queue on a Mac, so one pair is
    /// enough.
    fn of(queue: &AnyObject) -> Option<&'static Self> {
        let classes = CLASSES.get_or_init(|| Self::make(queue.class()));
        classes.as_ref().filter(|it| it.metal == queue.class())
    }

    fn make(metal: &'static AnyClass) -> Option<Self> {
        let mut class = ClassBuilder::new(c"N3WatchedQueue", metal)?;
        // SAFETY: these are the three ways to ask a queue for work, with the shapes that
        // Metal's `MTLCommandQueue.h` gives them.
        unsafe {
            class.add_method(sel!(commandBuffer), make as extern "C-unwind" fn(_, _) -> _);
            class.add_method(
                sel!(commandBufferWithUnretainedReferences),
                make as extern "C-unwind" fn(_, _) -> _,
            );
            class.add_method(
                sel!(commandBufferWithDescriptor:),
                make_with as extern "C-unwind" fn(_, _, _) -> _,
            );
        }
        let watched = class.register();
        Some(Self { metal, watched })
    }
}

extern "C-unwind" fn make(queue: &AnyObject, method: Sel) -> *mut AnyObject {
    make_and_keep(queue, |metal| {
        // SAFETY: the arguments are those that we were called with.
        unsafe { queue.send_super_message(metal, method, ()) }
    })
}

extern "C-unwind" fn make_with(
    queue: &AnyObject,
    method: Sel,
    descriptor: *mut AnyObject,
) -> *mut AnyObject {
    make_and_keep(queue, |metal| {
        // SAFETY: the arguments are those that we were called with.
        unsafe { queue.send_super_message(metal, method, (descriptor,)) }
    })
}

fn make_and_keep(
    queue: &AnyObject,
    make: impl FnOnce(&AnyClass) -> *mut AnyObject,
) -> *mut AnyObject {
    let Some(Some(classes)) = CLASSES.get() else {
        unreachable!("only queues with our class come here");
    };
    let work = make(classes.metal);
    // SAFETY: Metal's queues make command buffers or nothing.
    if let Some(work) = unsafe { Retained::retain(work.cast::<Commands>()) } {
        made()
            .entry(name(queue))
            .or_default()
            .push(Handed::new(work));
    }
    work
}

#[cfg(test)]
mod tests {
    use objc2_metal::{
        MTLBlitCommandEncoder, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue,
    };

    use super::*;
    use crate::metal::{Memory, device_of};
    use crate::testing::test_gpu;

    /// The card cannot be made to lose something. But work that never got there looks the same:
    /// it is not completed.
    #[test]
    fn work_that_does_not_end_well_is_noticed() {
        let device = device_of(&test_gpu().device).unwrap();
        let queue = WatchedQueue::new(&device).unwrap();
        let memory = Memory::new(&device, 64, "a test").unwrap();
        let work = || {
            let work = queue.raw().commandBuffer().unwrap();
            let pass = work.blitCommandEncoder().unwrap();
            pass.fillBuffer_range_value(&memory, objc2_foundation::NSRange::new(0, 64), 1);
            pass.endEncoding();
            work
        };
        queue.end().unwrap();
        for lost in 0..3 {
            for index in 0..3 {
                let work = work();
                if index != lost {
                    work.commit();
                }
            }
            assert!(matches!(queue.end(), Err(Error::LostWork)), "{lost}");
            work().commit();
            queue.end().unwrap();
        }
    }

    /// The libraries ask in different ways.
    #[test]
    fn no_way_to_ask_for_work_goes_unseen() {
        let device = device_of(&test_gpu().device).unwrap();
        let queue = WatchedQueue::new(&device).unwrap();
        let other = WatchedQueue::new(&device).unwrap();
        let descriptor = objc2_metal::MTLCommandBufferDescriptor::new();
        for ask in 0..3 {
            let work = match ask {
                0 => queue.raw().commandBuffer(),
                1 => queue.raw().commandBufferWithUnretainedReferences(),
                _ => queue.raw().commandBufferWithDescriptor(&descriptor),
            };
            assert!(work.is_some());
            other.end().unwrap();
            assert!(matches!(queue.end(), Err(Error::LostWork)), "{ask}");
        }
    }
}
