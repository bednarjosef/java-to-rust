import java.util.*;
import java.util.concurrent.*;

public class Listeners {
    interface Listener {
        void told(Bus bus, String what);
    }

    static class Bus {
        private final List<Listener> listeners = new CopyOnWriteArrayList<>();
        private final Map<String, List<Listener>> byKind = new TreeMap<>();
        private final Set<String> seen = new CopyOnWriteArraySet<>();
        private final Queue<String> waiting = new ConcurrentLinkedQueue<>();
        int count;

        void add(Listener l) {
            listeners.add(l);
        }

        void remove(Listener l) {
            listeners.remove(l);
        }

        void addFor(String kind, Listener l) {
            byKind.computeIfAbsent(kind, k -> new CopyOnWriteArrayList<>()).add(l);
        }

        void tell(String what) {
            seen.add(what);
            for (Listener l : listeners) {
                l.told(this, what);
            }
            for (Listener l : byKind.getOrDefault(what, List.of())) {
                l.told(this, what);
            }
        }
    }

    static class Once implements Listener {
        private final String name;

        Once(String name) {
            this.name = name;
        }

        @Override
        public void told(Bus bus, String what) {
            System.out.println(name + " hears " + what + " once");
            bus.remove(this);
            bus.waiting.add(name);
        }
    }

    static class Counter implements Listener {
        @Override
        public void told(Bus bus, String what) {
            bus.count++;
            if (bus.count == 2) {
                bus.add(new Once("late"));
            }
            System.out.println("told " + what + ", " + bus.listeners.size() + " listen");
        }
    }

    static int longest(List<String> names) {
        int most = 0;
        for (String n : new ArrayList<>(names)) {
            most = Math.max(most, n.length());
        }
        return most;
    }

    public static void main(String[] args) {
        Bus bus = new Bus();
        bus.add(new Once("first"));
        bus.add(new Counter());
        bus.add(new Once("second"));
        bus.addFor("open", new Counter());
        for (String what : List.of("open", "close", "open", "save")) {
            bus.tell(what);
        }
        System.out.println(bus.count + " " + bus.seen + " " + bus.waiting);
        System.out.println(longest(List.of("one", "three", "two")));
        while (!bus.waiting.isEmpty()) {
            System.out.print(bus.waiting.poll() + ";");
        }
        System.out.println();
    }
}
