import java.util.*;
import java.util.function.*;
import java.util.stream.*;

public class EventsAndStates {
    interface Event {
        int time();
    }

    record Arrival(int time, String who) implements Event {
    }

    record Departure(int time, String who, int stayed) implements Event {
    }

    record Tick(int time) implements Event {
    }

    @FunctionalInterface
    interface Listener<E extends Event> {
        void on(E event);

        default Listener<E> then(Listener<? super E> next) {
            return e -> {
                on(e);
                next.on(e);
            };
        }
    }

    static class Bus {
        private final List<Listener<Event>> all = new ArrayList<>();
        private final Map<String, List<Listener<Event>>> named = new LinkedHashMap<>();
        private int sent;

        void listen(Listener<Event> l) {
            all.add(l);
        }

        void listen(String name, Listener<Event> l) {
            named.computeIfAbsent(name, k -> new LinkedList<>()).add(l);
        }

        void send(Event e) {
            sent++;
            for (Listener<Event> l : all) {
                l.on(e);
            }
            String kind = switch (e) {
                case Arrival a -> "arrival";
                case Departure d -> "departure";
                default -> "other";
            };
            for (Listener<Event> l : named.getOrDefault(kind, Collections.emptyList())) {
                l.on(e);
            }
        }
    }

    enum State {
        IDLE, BUSY, CLOSED;

        State next(boolean work) {
            switch (this) {
                case IDLE:
                    if (work) {
                        return BUSY;
                    }
                    // falls through
                case BUSY:
                    return work ? BUSY : CLOSED;
                default:
                    return this;
            }
        }
    }

    static abstract class Machine {
        protected State state = State.IDLE;
        private final List<String> trace = new ArrayList<>();

        final void step(boolean work) {
            State before = state;
            state = state.next(work);
            if (before != state) {
                changed(before, state);
            }
        }

        protected void changed(State from, State to) {
            trace.add(from + ">" + to);
        }

        List<String> trace() {
            return Collections.unmodifiableList(trace);
        }
    }

    static class Loud extends Machine {
        int calls;

        @Override
        protected void changed(State from, State to) {
            super.changed(from, to);
            calls++;
            if (to == State.CLOSED) {
                super.changed(to, to);
            }
        }
    }

    static class Stats {
        int count;
        double sum;
        double least = Double.POSITIVE_INFINITY, most = Double.NEGATIVE_INFINITY;

        void add(double x) {
            count++;
            sum += x;
            least = Math.min(least, x);
            most = Math.max(most, x);
        }

        double mean() {
            return count == 0 ? 0 : sum / count;
        }
    }

    static final StringBuilder LOG = new StringBuilder();
    static final Map<String, Integer> here = new HashMap<>();

    public static void main(String[] args) {
        Bus bus = new Bus();
        Stats stats = new Stats();
        bus.listen(e -> LOG.append(e.time()).append(' '));
        bus.listen("arrival", e -> {
            if (e instanceof Arrival a && !here.containsKey(a.who())) {
                here.put(a.who(), a.time());
            }
        });
        Listener<Event> gone = e -> here.remove(((Departure) e).who());
        bus.listen("departure", gone.then(e -> stats.add(((Departure) e).stayed())));

        Queue<Event> queue = new PriorityQueue<>(Comparator.comparingInt(Event::time));
        Random random = new Random(42);
        for (int i = 0; i < 6; i++) {
            int at = random.nextInt(50);
            int stay = 1 + random.nextInt(20);
            queue.add(new Arrival(at, "p" + i));
            queue.add(new Departure(at + stay, "p" + i, stay));
        }
        queue.offer(new Tick(25));
        while (!queue.isEmpty()) {
            Event e = queue.poll();
            bus.send(e);
            if (e instanceof Tick) {
                System.out.println("here at " + e.time() + ": " + new TreeMap<>(here));
            }
        }
        System.out.println(LOG.toString().trim());
        System.out.printf("%d sent, %d left, mean %.3f in %.0f..%.0f%n", bus.sent, here.size(), stats.mean(), stats.least, stats.most);

        Loud loud = new Loud();
        Machine quiet = new Machine() {
        };
        boolean[] work = {false, true, true, false, true};
        for (boolean w : work) {
            loud.step(w);
            quiet.step(!w);
        }
        System.out.println(loud.trace() + " " + loud.calls + " " + quiet.trace() + " " + quiet.state);
        try {
            loud.trace().add("x");
        } catch (UnsupportedOperationException e) {
            System.out.println("unmodifiable " + e.getMessage());
        }

        Map<State, Integer> seen = new EnumMap<>(State.class);
        for (Machine m : new Machine[] {loud, quiet}) {
            seen.merge(m.state, 1, Integer::sum);
        }
        System.out.println(seen);

        record Point(int x, int y) {
            Point {
                if (x < 0) {
                    x = 0;
                }
            }

            Point(int both) {
                this(both, both);
            }

            Point plus(Point o) {
                return new Point(x + o.x, y + o.y);
            }

            static final Point ZERO = new Point(0);
        }
        Set<Point> points = new HashSet<>(List.of(new Point(1, 2), new Point(-3, 2), new Point(5)));
        Point total = points.stream().reduce(Point.ZERO, Point::plus);
        System.out.println(total + " " + points.contains(new Point(0, 2)) + " " + total.hashCode() + " " + total.equals(new Point(6, 9)));

        BiFunction<Integer, Integer, Integer> gcd = new BiFunction<>() {
            @Override
            public Integer apply(Integer a, Integer b) {
                return b == 0 ? a : apply(b, a % b);
            }
        };
        System.out.println(gcd.apply(84, 36) + " " + IntStream.rangeClosed(1, 5).mapToObj(i -> "*".repeat(i)).collect(Collectors.toList()));
        List<List<Integer>> nested = List.of(List.of(1, 2), List.of(), List.of(3));
        System.out.println(nested.stream().flatMap(List::stream).map(i -> i * i).toList() + " "
                + nested.stream().mapToInt(List::size).max());
        List<Integer> six = new ArrayList<>(List.of(1, 2, 3, 4, 5, 6));
        Iterator<Integer> it = six.iterator();
        int odd = 0;
        do {
            int v = it.next();
            if ((v & 1) == 0) {
                continue;
            }
            odd += v;
        } while (it.hasNext());
        System.out.println(odd);
    }
}
