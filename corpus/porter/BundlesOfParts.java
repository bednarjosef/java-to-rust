import java.util.*;
import java.util.function.*;

public class BundlesOfParts {
    static class Moves {
        final List<Integer> path = new ArrayList<>();
        int steps;
        void go(int to) { path.add(to); steps += Math.abs(to); }
    }

    static class Aim {
        int shots;
        String at = "nobody";
        void choose(String name) { at = name; shots++; }
    }

    record State(Body body, Moves moves, Aim aim, int speed) {}

    static class Body {
        final String name;
        int x;
        private State state;

        Body(String name, int speed) {
            this.name = name;
            Moves moves = new Moves();
            state = new State(this, moves, new Aim(), speed);
        }

        State state() { return state; }

        void change(int speed) {
            State old = state;
            state = new State(old.body(), old.moves(), old.aim(), speed);
            state.moves().steps++;
        }
    }

    /** Asks about one body among the others, for as long as its turn is. */
    static class Questions {
        private final State state;
        private final List<Body> all;
        private final Function<Body, State> states;

        Questions(State state, List<Body> all, Function<Body, State> states) {
            this.state = state;
            this.all = all;
            this.states = states;
        }

        Body nearest() {
            Body best = null;
            for (Body b : all) {
                if (b == state.body()) continue;
                if (best == null || distance(b) < distance(best)) best = b;
            }
            return best;
        }

        int distance(Body b) { return Math.abs(b.x - state.body().x); }

        int fastest() {
            int most = state.speed();
            for (Body b : all) most = Math.max(most, states.apply(b).speed());
            return most;
        }
    }

    static class Field {
        final List<Body> all = new ArrayList<>();

        void step(int round) {
            for (Body b : all) {
                Questions asks = new Questions(b.state(), all, o -> o.state());
                Body near = asks.nearest();
                b.state().aim().choose(near.name);
                int way = Integer.signum(near.x - b.x) * Math.min(b.state().speed(), asks.distance(near));
                b.x += way;
                b.state().moves().go(way);
                if (asks.fastest() > 3 * b.state().speed()) System.out.println(b.name + " is slow");
                if (round == 2) b.change(b.state().speed() + 1);
            }
        }
    }

    public static void main(String[] args) {
        Field field = new Field();
        String[] names = {"ann", "bo", "cy", "di"};
        for (int i = 0; i < names.length; i++) {
            Body b = new Body(names[i], 1 + i * 2);
            b.x = i * i * 7;
            field.all.add(b);
        }
        for (int i = 0; i < 6; i++) field.step(i);
        for (Body b : field.all) {
            State s = b.state();
            System.out.println(b.name + " " + b.x + " " + s.moves().path + " " + s.moves().steps + " "
                + s.aim().at + " " + s.aim().shots + " " + s.speed());
        }
    }
}
