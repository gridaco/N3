// How much work a thread does.
//
// Nobody can interrupt a program on the graphics card. One that runs for too long takes the
// card away from everybody else, until the system restarts it for all of them. And how
// long a loop runs often depends on the scene. So every such loop says how much work comes
// next, and asks whether it may go on.
//
// Two things are counted:
//
//   work    what it takes of a card that is busy all over, in tenths of a nanosecond on an
//           M4 Pro. Other cards take longer or shorter, but for all kinds of work by about
//           the same factor.
//   steps   what it takes of the thread. The card has thousands of them at work at a time,
//           so each is slow: one step of any loop takes about 0.4 microseconds, and twice
//           that while the card saves power. A pass ends with its slowest thread, however
//           few there are.

const WORK_PER_PATH = 8u;
const WORK_PER_SEARCH_STEP = 2u;
const WORK_PER_ROW = 1u;
const WORK_PER_OCTAVE = 1u;
// In the tree of lights: for looking whether a ray crosses a branch, for choosing one, and for
// what a light gives to a ray that does cross it.
const WORK_PER_LIGHT = 1u;
const WORK_PER_FORK = 8u;
const WORK_PER_CROSSED_LIGHT = 32u;

// What one thread may do in one pass at most. So every pass ends, after about 30
// milliseconds, or 60 while the card saves power. No thread comes near it in a scene that
// makes sense.
const MOST_STEPS = 65536u;

// Asking the others takes time too, so a thread asks only after this much.
const WORK_BETWEEN_QUESTIONS = 1024u;

// What this thread has done, and how much of it the others know about. As long as there was enough
// to do for everybody, nobody had to wait for its steps.
var<private> steps_done: u32;
var<private> steps_shared: u32;
var<private> work_done: u32;
var<private> work_told: u32;
// Somebody has said no. That is true for all loops, not only for the one that has asked.
var<private> has_to_stop: bool;

// Before some more steps. False: the thread has to stop here, and what it was about to find
// out stays unknown.
fn may_do(steps: u32, work: u32) -> bool {
    steps_done += steps;
    work_done += work;
    if work_done - work_told >= WORK_BETWEEN_QUESTIONS {
        tell_work();
    }
    return !has_to_stop && !is_exhausted();
}

// At the end of every pass, too. The function `share_work` belongs to whoever uses this. It
// adds up the work of all threads and says whether they may go on. And it remembers the most
// steps of one thread that others had to wait for.
fn tell_work() {
    let may_go_on = share_work(work_done - work_told, steps_done - steps_shared);
    work_told = work_done;
    has_to_stop = has_to_stop || !may_go_on;
}

// Whether this thread has done more than any thread should.
fn is_exhausted() -> bool {
    return steps_done > MOST_STEPS;
}
