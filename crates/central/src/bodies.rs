//! Goes over the code of all methods on all cores, for passes that look at one method at a time.

use crate::ir::Stmt;
use crate::left;
use crate::specialize::{Closed, MethodKey};
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many methods a thread takes at a time. With fewer in the program, there is only one thread.
const SOME: usize = 32;

/// Changes the code of each method. The program is as it was before for all of them.
pub fn rewrite(p: &mut Closed, run: impl Fn(&Closed, &MethodKey, &mut Vec<Stmt>) + Sync) {
    let all: Vec<(&MethodKey, &Vec<Stmt>)> =
        p.methods.iter().filter_map(|(k, m)| Some((k, m.body.as_ref()?))).collect();
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let from = next.fetch_add(SOME, Ordering::Relaxed);
            if from >= all.len() {
                return done;
            }
            for (i, (k, body)) in all.iter().enumerate().skip(from).take(SOME) {
                let mut body = (*body).clone();
                run(p, k, &mut body);
                done.push((i, body));
            }
        }
    };
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()).min(all.len().div_ceil(SOME));
    let mut done = Vec::new();
    if cores > 1 {
        std::thread::scope(|s| {
            let threads: Vec<_> = (0..cores).map(|_| s.spawn(|| left::apart(work))).collect();
            for t in threads {
                match t.join() {
                    Ok(Ok(some)) => done.extend(some),
                    Ok(Err(fault)) => fault.raise(),
                    Err(fault) => std::panic::resume_unwind(fault),
                }
            }
        });
        done.sort_by_key(|(i, _)| *i);
    } else {
        done = work();
    }
    let bodies = p.methods.values_mut().filter_map(|m| m.body.as_mut());
    bodies.zip(done).for_each(|(body, (_, new))| *body = new);
}
