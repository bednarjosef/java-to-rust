import java.util.ArrayList;
import java.util.List;

/** Runs of actions that know their action by themselves, and that the class above them knows too. */
public class HeldTwice {
    static abstract class Action {
        final String name;

        Action(String name) {
            this.name = name;
        }

        abstract Run start(int level);
    }

    static abstract class Run {
        protected final Action action;
        private int steps;

        Run(Action action) {
            this.action = action;
        }

        boolean step() {
            steps++;
            return advance();
        }

        abstract boolean advance();

        String report() {
            return action.name + " after " + steps;
        }
    }

    static final class Wait extends Action {
        private final int time;

        Wait(String name, int time) {
            super(name);
            this.time = time;
        }

        @Override
        Run start(int level) {
            return new Waiting(this, level);
        }
    }

    static final class Waiting extends Run {
        private final Wait wait;
        private int left;

        Waiting(Wait wait, int level) {
            super(wait);
            this.wait = wait;
            this.left = wait.time + level;
        }

        @Override
        boolean advance() {
            left -= 1 + wait.time / 4;
            return left > 0;
        }
    }

    static final class Shoot extends Action {
        private final int[] damages;

        Shoot(String name, int... damages) {
            super(name);
            this.damages = damages;
        }

        @Override
        Run start(int level) {
            return new Shooting(level);
        }

        private final class Shooting extends Run {
            private final int level;
            private int next;
            private int total;

            Shooting(int level) {
                super(Shoot.this);
                this.level = level;
            }

            @Override
            boolean advance() {
                total += damages[next] * level;
                next++;
                return next < damages.length;
            }

            @Override
            String report() {
                return super.report() + " with " + total;
            }
        }
    }

    /** Where it starts from is where it is only at the start. */
    static final class Walk extends Action {
        private final int length;

        Walk(String name, int length) {
            super(name);
            this.length = length;
        }

        @Override
        Run start(int level) {
            return new Walking(this, 10 * level);
        }
    }

    static final class Walking extends Run {
        private final Walk walk;
        private final int from;
        private int at;

        Walking(Walk walk, int from) {
            super(walk);
            this.walk = walk;
            this.at = from;
            this.from = from;
        }

        @Override
        boolean advance() {
            at += 3;
            return at - from < walk.length;
        }

        @Override
        String report() {
            return super.report() + " from " + from + " to " + at;
        }
    }

    public static void main(String[] args) {
        List<Action> actions =
            List.of(new Wait("wait", 9), new Shoot("shoot", 5, 7, 11), new Walk("walk", 8));
        List<Run> running = new ArrayList<>();
        for (int level = 1; level <= 2; level++) {
            for (Action action : actions) {
                running.add(action.start(level));
            }
        }
        int round = 0;
        while (!running.isEmpty()) {
            round++;
            List<Run> going = new ArrayList<>();
            for (Run run : running) {
                if (run.step()) {
                    going.add(run);
                } else {
                    System.out.println(round + ": " + run.report());
                }
            }
            running = going;
        }
    }
}
