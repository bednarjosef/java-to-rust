import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.PriorityQueue;
import java.util.Set;

/** Objects that are equal to themselves only: in lists with gaps, in sets, and in a queue that has an order. */
public class SoughtBySame {
    static class Stop {
        final String name;

        Stop(String name) {
            this.name = name;
        }
    }

    static class Line {
        final Stop from;
        final Stop to;
        final int minutes;

        Line(Stop from, Stop to, int minutes) {
            this.from = from;
            this.to = to;
            this.minutes = minutes;
        }
    }

    static class Net {
        final List<Stop> stops = new ArrayList<>();
        final List<Line> lines = new ArrayList<>();

        Stop stop(String name) {
            for (Stop stop : stops) {
                if (stop != null && stop.name.equals(name)) {
                    return stop;
                }
            }
            return null;
        }

        void line(String from, String to, int minutes) {
            Stop one = stop(from);
            Stop other = stop(to);
            if (one == null) {
                one = new Stop(from);
                stops.add(one);
            }
            if (other == null) {
                other = new Stop(to);
                stops.add(other);
            }
            lines.add(new Line(one, other, minutes));
        }

        List<Stop> reached(Stop from, List<Stop> seen) {
            seen.add(from);
            for (Line line : lines) {
                if (line.from.equals(from) && !seen.contains(line.to)) {
                    reached(line.to, seen);
                }
            }
            return seen;
        }

        int parts() {
            int parts = 0;
            Set<Stop> seen = new HashSet<>();
            for (Stop stop : stops) {
                if (seen.add(stop)) {
                    seen.addAll(reached(stop, new ArrayList<>()));
                    parts++;
                }
            }
            return parts;
        }

        /** The shortest lines, each once, however often it is in the queue. */
        String shortest(int count) {
            PriorityQueue<Line> queue = new PriorityQueue<>((a, b) -> a.minutes - b.minutes);
            queue.addAll(lines);
            queue.add(lines.get(0));
            Set<Line> taken = new HashSet<>();
            StringBuilder text = new StringBuilder();
            while (!queue.isEmpty() && taken.size() < count) {
                Line line = queue.poll();
                if (taken.add(line)) {
                    text.append(line.minutes).append(' ');
                }
            }
            return text.toString();
        }
    }

    public static void main(String[] args) {
        Net net = new Net();
        net.line("Bridge", "Market", 4);
        net.line("Market", "Park", 7);
        net.line("Park", "Bridge", 9);
        net.line("Harbour", "Lighthouse", 2);
        System.out.println(net.stops.size() + " stops in " + net.parts() + " parts");
        System.out.println(net.shortest(3));
        List<Stop> route = new ArrayList<>(List.of(net.stop("Park"), net.stop("Market")));
        route.add(null);
        System.out.println(route.contains(net.stop("Market")) + " " + route.contains(net.stop("Harbour"))
                + " " + route.contains(net.stop("Nowhere")) + " " + route.contains(new Stop("Park")));
    }
}
