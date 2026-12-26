import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

// Copies that are only asked for something, and numbers whose text stands alone.
public class AskedOfACopy {
    static class Track {
        private final int[] times;
        private final List<String> names;
        int laps;

        Track(int[] times, List<String> names) {
            this.times = times.clone();
            this.names = new ArrayList<>(names);
        }

        int[] times() {
            return times.clone();
        }

        List<String> names() {
            return new ArrayList<>(names);
        }

        int size() {
            return times().length;
        }

        String first() {
            return names().get(0);
        }

        String lap() {
            return "" + (laps + 1);
        }

        String hours(int minutes) {
            String hours = String.valueOf(minutes / 60);
            String rest = "" + minutes % 60;
            return hours + "h" + (rest.length() < 2 ? "0" + rest : rest);
        }
    }

    public static void main(String[] args) {
        int[] times = {61, 75, 59};
        Track track = new Track(times, Arrays.asList("ann", "bob"));
        times[0] = 0;
        int[] own = track.times();
        own[1] = 0;
        System.out.println(track.size() + " " + track.times()[0] + " " + track.times()[1] + " " + own[1]);
        List<String> names = track.names();
        names.add("cid");
        System.out.println(track.first() + " " + track.names().size() + " " + names.size() + " " + track.names().contains("bob"));
        track.laps = 4;
        String lap = track.lap();
        track.laps++;
        System.out.println(lap + " " + track.lap() + " " + track.hours(125) + " " + track.hours(600));
    }
}
