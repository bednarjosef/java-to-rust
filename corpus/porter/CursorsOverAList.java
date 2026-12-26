import java.util.*;

/** An iterator over a list that somebody else owns, and a view of a part of it. */
public class CursorsOverAList {
    record Reading(String sensor, int minute, double value) {}

    /** Goes through the readings of one sensor. */
    static final class Cursor implements Iterator<Reading> {
        private final List<Reading> all;
        private final String sensor;
        private int at = -1;

        Cursor(List<Reading> all, String sensor) {
            this.all = all;
            this.sensor = sensor;
            skip();
        }

        private void skip() {
            at++;
            while (at < all.size() && !all.get(at).sensor().equals(sensor)) at++;
        }

        public boolean hasNext() { return at < all.size(); }

        public Reading next() {
            Reading found = all.get(at);
            skip();
            return found;
        }
    }

    /** The last few readings. */
    static final class Window {
        private final List<Reading> all;
        private int from;
        private int to;

        Window(List<Reading> all, int size) {
            this.all = all;
            this.from = 0;
            this.to = Math.min(size, all.size());
        }

        boolean slide() {
            if (to == all.size()) return false;
            from++;
            to++;
            return true;
        }

        double mean() {
            double sum = 0;
            for (int i = from; i < to; i++) sum += all.get(i).value();
            return sum / (to - from);
        }

        Reading first() { return all.get(from); }
    }

    static class Station {
        private final List<Reading> readings = new ArrayList<>();

        void record(String sensor, int minute, double value) { readings.add(new Reading(sensor, minute, value)); }

        double highest(String sensor) {
            double best = Double.NEGATIVE_INFINITY;
            Cursor cursor = new Cursor(readings, sensor);
            while (cursor.hasNext()) best = Math.max(best, cursor.next().value());
            return best;
        }

        int rises(String sensor) {
            int count = 0;
            Cursor cursor = new Cursor(readings, sensor);
            if (!cursor.hasNext()) return 0;
            Reading last = cursor.next();
            while (cursor.hasNext()) {
                Reading next = cursor.next();
                if (next.value() > last.value()) count++;
                last = next;
            }
            return count;
        }

        String calmest(int size) {
            Window window = new Window(readings, size);
            double least = window.mean();
            Reading start = window.first();
            while (window.slide()) {
                double mean = window.mean();
                if (mean < least) {
                    least = mean;
                    start = window.first();
                }
            }
            return start.sensor() + " at " + start.minute() + " (" + Math.round(least * 10) + ")";
        }
    }

    public static void main(String[] args) {
        Station station = new Station();
        double[] values = { 3, 5, 2, 8, 6, 7, 1, 0, 4, 9 };
        for (int i = 0; i < values.length; i++) station.record(i % 3 == 0 ? "roof" : "cellar", i * 5, values[i]);
        System.out.println(station.highest("roof") + " " + station.highest("cellar"));
        System.out.println(station.rises("roof") + " " + station.rises("cellar") + " " + station.rises("attic"));
        System.out.println(station.calmest(3));
        station.record("roof", 60, 11);
        System.out.println(station.highest("roof"));
    }
}
