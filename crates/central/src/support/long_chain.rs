/// The nodes of a long chain as a red-black tree. The chain stays, and gives the order; the tree
/// says where in the chain a new node goes.
#[derive(Clone)]
struct Tree {
    root: u32,
    /// Of each node: whether it is red, and what is below it on the left and on the right.
    nodes: HashMap<u32, (bool, [u32; 2])>,
}

impl Tree {
    fn red(&self, at: u32) -> bool {
        self.nodes.get(&at).is_some_and(|n| n.0)
    }

    fn below(&self, at: u32, side: usize) -> u32 {
        self.nodes.get(&at).map_or(END, |n| n.1[side])
    }

    fn paint(&mut self, at: u32, red: bool) {
        self.nodes.entry(at).and_modify(|n| n.0 = red);
    }

    fn hang(&mut self, at: u32, side: usize, below: u32) {
        self.nodes.entry(at).and_modify(|n| n.1[side] = below);
    }

    /// Lifts what is below `at` on that side above it, and gives it.
    fn lift(&mut self, at: u32, side: usize) -> u32 {
        let up = self.below(at, side);
        self.hang(at, side, self.below(up, 1 - side));
        self.hang(up, 1 - side, at);
        up
    }

    /// Adds a node, and gives the one that it hangs below. `side` says where a node belongs, seen
    /// from another.
    fn add(&mut self, new: u32, side: &impl Fn(u32, u32) -> usize) -> u32 {
        let mut above = END;
        self.root = self.add_below(self.root, new, side, &mut above);
        self.paint(self.root, false);
        above
    }

    /// Gives what is there instead of `at` then.
    fn add_below(&mut self, at: u32, new: u32, side: &impl Fn(u32, u32) -> usize, above: &mut u32) -> u32 {
        if at == END {
            self.nodes.insert(new, (true, [END, END]));
            return new;
        }
        *above = at;
        let s = side(new, at);
        let child = self.add_below(self.below(at, s), new, side, above);
        self.hang(at, s, child);
        let (inner, outer) = (self.below(child, 1 - s), self.below(child, s));
        if !self.red(child) || !self.red(inner) && !self.red(outer) {
            return at;
        }
        // Two red ones in a row.
        let other = self.below(at, 1 - s);
        self.paint(at, true);
        if self.red(other) {
            self.paint(child, false);
            self.paint(other, false);
            return at;
        }
        if self.red(inner) {
            let inner = self.lift(child, 1 - s);
            self.hang(at, s, inner);
        }
        let up = self.lift(at, s);
        self.paint(up, false);
        up
    }

    fn remove(&mut self, gone: u32, side: &impl Fn(u32, u32) -> usize) {
        self.root = self.remove_below(self.root, gone, side).0;
    }

    /// Gives what is there instead of `at` then, and whether it has one black node too few on every
    /// way down.
    fn remove_below(&mut self, at: u32, gone: u32, side: &impl Fn(u32, u32) -> usize) -> (u32, bool) {
        if at != gone {
            let s = side(gone, at);
            let (child, lacks) = self.remove_below(self.below(at, s), gone, side);
            self.hang(at, s, child);
            return if lacks { self.fill(at, s) } else { (at, false) };
        }
        let (red, [left, right]) = self.nodes[&at];
        if left != END && right != END {
            // The next node takes its place.
            let mut next = right;
            while self.below(next, 0) != END {
                next = self.below(next, 0);
            }
            let (right, lacks) = self.remove_below(right, next, side);
            self.nodes.remove(&at);
            self.nodes.insert(next, (red, [left, right]));
            return if lacks { self.fill(next, 1) } else { (next, false) };
        }
        self.nodes.remove(&at);
        let child = if left != END { left } else { right };
        let lacks = !red && !self.red(child);
        self.paint(child, false);
        (child, lacks)
    }

    /// Makes up for the black node that `at` lacks on side `s`.
    fn fill(&mut self, at: u32, s: usize) -> (u32, bool) {
        let mut other = self.below(at, 1 - s);
        if self.red(other) {
            self.paint(other, false);
            self.paint(at, true);
            let up = self.lift(at, 1 - s);
            let filled = self.fill(at, s).0;
            self.hang(up, s, filled);
            return (up, false);
        }
        let red = self.red(at);
        self.paint(at, false);
        let (near, far) = (self.below(other, s), self.below(other, 1 - s));
        if !self.red(near) && !self.red(far) {
            self.paint(other, true);
            return (at, !red);
        }
        if !self.red(far) {
            self.paint(other, true);
            other = self.lift(other, s);
            self.hang(at, 1 - s, other);
        }
        self.paint(other, red);
        self.paint(self.below(other, 1 - s), false);
        (self.lift(at, 1 - s), false)
    }
}
